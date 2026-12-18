"""The 30 larger tasks (6.1d) under the protocol of eval61: build an answer DIRECTORY, run the task's black-box driver on it.

The library behind `check.py --set large`, `prepare_run.py --set large` and `finish_run.py`; no model is called.

A task is a directory of `bench/gen/eval61_large/` (`task.md`, `tests/run.py`, `meta.json`, references; see its README).
A solver's answer is a directory `answer/` with the files of the program, laid out by the language's own convention
(`LAYOUT` below, repeated in `prompt_large_<lang>.md`):

    python  main.py + NAME.py                      run `python main.py`
    ts      main.ts + NAME.ts (imports end in .ts) type-checked with tsc --strict, run `node main.ts`
    rust    main.rs + NAME.rs (`mod NAME;`)        `rustc -O --edition 2021 main.rs`, no cargo, std only
    go      main.go + other.go (package main)      `go build` of the directory; go.mod is provided by the harness
    siqod   src/main.sq + src/NAME.sq              a package; siq.toml is provided by the harness; native `siq build`
            (a `main.sq` at the root instead of `src/main.sq` is accepted, as the compiler does since 6.1j)

Provided files (siq.toml, go.mod) are written over the answer's before every check, so a solver never loses a check to
them and never pays tokens for them. Per check: build (the compiler's message is the repair message), then
`python tests/run.py --test-timeout T --total-timeout TT -- CMD` (the driver of the task; CMD starts the program),
in the answer directory. The driver kills the servers it starts by process tree; this module runs it inside a Windows job
object (everything it started dies with it) or tags its processes on Linux and sweeps them, so nothing is left behind.

--os win|wsl: where the programs are built and run. `win` is the default, except Go, which is installed in WSL only (as in the
100-task harness), so Go always runs in WSL. `wsl` runs EVERYTHING in WSL (Ubuntu): Python 3.12, rustc, go, node, and Siqod built on
the host with `--target linux`. A final grading (`final=True`) also measures every passing test one at a time behind
`measure.py` (CPU seconds, wall seconds and peak memory of the program's processes, not of the test driver).
"""
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import time
import uuid

import harness

HERE = harness.HERE
ROOT = harness.ROOT
WIN = harness.WIN
LARGE_DIR = os.path.join(ROOT, "bench", "gen", "eval61_large")
MEASURE = os.path.join(HERE, "measure.py")
LANGS = harness.LANGS
CATEGORIES = {"a": "multifile", "b": "server", "c": "parser", "d": "concurrent", "e": "data", "f": "repair"}
ENTRY = {"siqod": "src/main.sq", "python": "main.py", "ts": "main.ts", "rust": "main.rs", "go": "main.go"}
SRC_EXT = {"siqod": (".sq",), "python": (".py",), "ts": (".ts",), "rust": (".rs",), "go": (".go",)}
SIQ_TOML = ('[package]\nname = "answer"\nversion = "0.1.0"\nedition = "2027"\n\n'
            '[caps]\nallow = ["io", "fs", "net", "env", "time", "async"]\n')
GO_MOD = "module answer\n\ngo 1.22\n"
PROVIDED = {"siqod": {"siq.toml": SIQ_TOML}, "go": {"go.mod": GO_MOD}}
TEST_TIMEOUT = 20.0     # seconds per test (the driver's own default)
TOTAL_TIMEOUT = 120.0   # seconds for all the tests of one check
MEM_MB = 1024           # Windows: committed memory per process; Linux: see AS_MB
AS_MB = {"ts": 16384}   # Linux RLIMIT_AS of the driver's tree, 8 GB by default (V8 and Go reserve address space)
MSG_LIMIT = 3000        # characters of a compiler message shown to a solver (the 100-task harness: 1,800)
DIFF_LIMIT = 900        # characters of one failing test's diff in a check message
SHOWN_FAILS = 3         # failing tests shown in full (the rest by name)
MAX_FILES = 40
MAX_BYTES = 300000
WSL_PATHS = {"cargo": "/root/.cargo/bin", "go": "/usr/local/go/bin"}


# --------------------------------------------------------------------------------------------- the tasks

def task_ids():
    return sorted(n for n in os.listdir(LARGE_DIR) if os.path.isfile(os.path.join(LARGE_DIR, n, "meta.json")))


def resolve(x):
    """`a01` or `a01-ledger` to the full id."""
    ids = task_ids()
    if x in ids:
        return x
    hit = [i for i in ids if i == x or i.startswith(x + "-") or i.startswith(x)]
    if len(hit) != 1:
        raise SystemExit(f"task {x!r} is not one of the large tasks ({len(hit)} matches)")
    return hit[0]


def task_dir(tid):
    return os.path.join(LARGE_DIR, tid)


def load_large(tid):
    """(task text, meta) of a large task; meta gets `slug` and `category` like the small ones' cases.json."""
    tid = resolve(tid)
    with open(os.path.join(task_dir(tid), "task.md"), encoding="utf-8") as f:
        text = f.read().replace("\r\n", "\n")
    with open(os.path.join(task_dir(tid), "meta.json"), encoding="utf-8") as f:
        meta = json.load(f)
    meta["slug"] = tid
    meta["category"] = CATEGORIES[tid[0]]
    return text, meta


def is_repair(tid):
    return tid.startswith("f")


def program_dir(tid, lang, kind):
    """Directory of the reference (`ref`) or the buggy (`buggy`) program of a task in a language, or None."""
    d = os.path.join(task_dir(tid), kind, lang)
    return d if os.path.isdir(d) else None


def stage_program(src, lang, dest):
    """Copy a program of the tasks' layout (ref/ and buggy/) into the answer layout of `lang` at `dest`.
    Only Siqod differs: the tasks keep single files as `main.sq` and packages as `siq.toml` + `src/`; the answers are always `src/`."""
    os.makedirs(dest, exist_ok=True)
    if lang == "siqod":
        sub = os.path.join(src, "src")
        base = sub if os.path.isdir(sub) else src
        os.makedirs(os.path.join(dest, "src"), exist_ok=True)
        for n in sorted(os.listdir(base)):
            if n.endswith(".sq"):
                shutil.copyfile(os.path.join(base, n), os.path.join(dest, "src", n))
        return dest
    for r, _, files in os.walk(src):
        for n in files:
            rel = os.path.relpath(os.path.join(r, n), src)
            if "__pycache__" in rel or rel.endswith(".pyc"):
                continue
            os.makedirs(os.path.dirname(os.path.join(dest, rel)) or dest, exist_ok=True)
            shutil.copyfile(os.path.join(r, n), os.path.join(dest, rel))
    return dest


def write_provided(lang, ans):
    for name, text in PROVIDED.get(lang, {}).items():
        with open(os.path.join(ans, name), "w", encoding="utf-8", newline="\n") as f:
            f.write(text)


def source_files(ans, lang):
    out = []
    for r, ds, files in os.walk(ans):
        ds[:] = [d for d in ds if d not in ("__pycache__", "node_modules", ".git")]
        for n in sorted(files):
            if n.endswith(SRC_EXT[lang]):
                out.append(os.path.join(r, n))
    return sorted(out)


def answer_stats(ans, lang):
    """Tokens (tiktoken cl100k_base) and bytes over all the source files of the answer, the files that count and the others."""
    files = source_files(ans, lang)
    toks = size = 0
    for p in files:
        with open(p, "rb") as f:
            data = f.read()
        size += len(data)
        toks += harness.count_tokens(data.decode("utf-8", "replace"))
    other = []
    for r, ds, fs in os.walk(ans):
        ds[:] = [d for d in ds if d not in ("__pycache__", "node_modules", ".git")]
        for n in fs:
            rel = os.path.relpath(os.path.join(r, n), ans).replace("\\", "/")
            if not n.endswith(SRC_EXT[lang]) and rel not in PROVIDED.get(lang, {}):
                other.append(rel)
    return {"answer_tokens": toks, "source_bytes": size, "files": [os.path.relpath(p, ans).replace("\\", "/") for p in files],
            "ignored_files": sorted(other)}


def snapshot(ans, dest):
    """Copy the answer directory (source files and whatever else is small) to `dest` for the log."""
    if os.path.isdir(dest):
        shutil.rmtree(dest)
    shutil.copytree(ans, dest, ignore=shutil.ignore_patterns("__pycache__", "node_modules", ".git", "*.pyc", "prog", "prog.exe"))
    return dest


# --------------------------------------------------------------------------------------------- processes

def sweep(tag):
    """Linux: kill every process that carries T61_TAG=tag in its environment (servers escape the driver's process group)."""
    if WIN:
        return 0
    n = 0
    for pid in os.listdir("/proc"):
        if not pid.isdigit() or int(pid) == os.getpid():
            continue
        try:
            with open(f"/proc/{pid}/environ", "rb") as f:
                env = f.read()
        except OSError:
            continue
        if ("T61_TAG=" + tag).encode() in env.split(b"\0"):
            try:
                os.kill(int(pid), 9)
                n += 1
            except OSError:
                pass
    return n


def _tool(cmd, cwd=None, env=None, time_s=180):
    try:
        r = subprocess.run(cmd, capture_output=True, text=True, encoding="utf-8", errors="replace", cwd=cwd, env=env, timeout=time_s)
        return r.returncode, r.stdout or "", r.stderr or ""
    except subprocess.TimeoutExpired:
        return 124, "", f"{os.path.basename(cmd[0])} timed out after {time_s} s"
    except OSError as e:
        return 127, "", f"cannot start {cmd[0]}: {e}"


def tool_env():
    env = dict(os.environ)
    if not WIN:
        for p in WSL_PATHS.values():
            if os.path.isdir(p) and p not in env.get("PATH", ""):
                env["PATH"] = env.get("PATH", "") + ":" + p
        env.setdefault("HOME", "/root")
    return env


def tsc_paths():
    """(tsc, typeRoots): on Linux under /mnt (9p, slow) a copy of tools/node_modules on the native disk, made once."""
    tsc, types = harness.TSC, harness.TYPES
    if not WIN and tsc.startswith("/mnt/") and os.path.exists(tsc):
        dest = "/root/.cache/t61tools"
        if not os.path.exists(os.path.join(dest, "node_modules", "typescript", "bin", "tsc")):
            os.makedirs(dest, exist_ok=True)
            shutil.copytree(os.path.join(HERE, "tools", "node_modules"), os.path.join(dest, "node_modules"), dirs_exist_ok=True)
        return os.path.join(dest, "node_modules", "typescript", "bin", "tsc"), os.path.join(dest, "node_modules", "@types")
    return tsc, types


def node_binary():
    """The node to run TypeScript with, and whether it strips types itself (Node >= 22.18 / 23.6)."""
    node = os.environ.get("T61_NODE") or "node"
    d = tempfile.mkdtemp(prefix="t61n-")
    try:
        p = os.path.join(d, "x.ts")
        with open(p, "w") as f:
            f.write("const x: number = 1;\nconsole.log(x);\n")
        rc, out, err = _tool([node, p], time_s=30)
        return node, rc == 0 and out.strip() == "1"
    finally:
        shutil.rmtree(d, ignore_errors=True)


# --------------------------------------------------------------------------------------------- building

def build(lang, work, ans, job):
    """Compile the answer in `ans`: {ok, message, cmd, binary_bytes, note, compile_s}. The executable goes to `work`."""
    t0 = time.perf_counter()
    res = {"ok": False, "message": "", "cmd": None, "binary_bytes": 0, "note": ""}
    env = tool_env()
    exe = os.path.join(work, "prog.exe" if WIN else "prog")
    entry = ENTRY[lang]
    has_entry = os.path.isfile(os.path.join(ans, entry)) or (lang == "siqod" and os.path.isfile(os.path.join(ans, "main.sq")))
    if not has_entry:
        res["message"] = f"No `{entry}` in the answer directory: that is the entry point of a {lang} program (see the layout in the instruction)."
        return res
    files = source_files(ans, lang)
    total = sum(os.path.getsize(p) for p in files)
    if len(files) > MAX_FILES or total > MAX_BYTES:
        res["message"] = f"Too many files or too large: {len(files)} source files, {total} bytes (limits {MAX_FILES} files, {MAX_BYTES} bytes)."
        return res
    rel = [os.path.relpath(p, ans) for p in files]
    if lang == "siqod":
        if job.get("prebuilt"):
            res.update(ok=True, cmd=[exe], binary_bytes=os.path.getsize(exe))
        else:
            siq = harness.siq_path()
            rc, out, err = _tool([siq, "check", "--brief"], cwd=ans, env=env)
            if rc != 0:
                res["message"] = harness.truncate(out + err, MSG_LIMIT)
            else:
                cmd = [siq, "build", "-o", exe] + (["--target", "linux"] if job.get("target_linux") else [])
                rc, out, err = _tool(cmd, cwd=ans, env=env)
                if rc != 0:
                    res["message"] = harness.truncate("build failed:\n" + out + err, MSG_LIMIT)
                else:
                    res.update(ok=True, cmd=[exe], binary_bytes=os.path.getsize(exe))
    elif lang == "python":
        rc, out, err = _tool([sys.executable, "-m", "py_compile"] + rel, cwd=ans, env=env)
        if rc != 0:
            res["message"] = harness.truncate(err or out, MSG_LIMIT)
        else:
            res.update(ok=True, cmd=[sys.executable, "-X", "utf8", os.path.join(ans, "main.py")])
    elif lang == "rust":
        rc, out, err = _tool(["rustc", "-O", "--edition", "2021", "--color", "never", "-o", exe, "main.rs"], cwd=ans, env=env)
        if rc != 0:
            res["message"] = harness.truncate(err or out, MSG_LIMIT)
        else:
            res.update(ok=True, cmd=[exe], binary_bytes=os.path.getsize(exe))
    elif lang == "go":
        genv = dict(env, GOFLAGS="-buildvcs=false", CGO_ENABLED="0", GO111MODULE="on", GOTOOLCHAIN="local")
        rc, out, err = _tool(["go", "build", "-o", exe, "."], cwd=ans, env=genv)
        if rc != 0:
            res["message"] = harness.truncate(err or out, MSG_LIMIT)
        else:
            res.update(ok=True, cmd=[exe], binary_bytes=os.path.getsize(exe))
    elif lang == "ts":
        node, strips = node_binary()
        tsc, types = tsc_paths()
        flags = ["--noEmit", "--strict", "--target", "es2022", "--lib", "es2022", "--module", "esnext", "--moduleResolution", "bundler",
                 "--esModuleInterop", "--skipLibCheck", "--erasableSyntaxOnly", "--allowImportingTsExtensions",
                 "--typeRoots", types, "--types", "node", "--pretty", "false"]
        if job.get("typecheck", True) and os.path.exists(tsc):
            rc, out, err = _tool([node, tsc] + flags + rel, cwd=ans, env=env)
            if rc != 0:
                res["message"] = harness.truncate(out or err, MSG_LIMIT)
                res["compile_s"] = time.perf_counter() - t0
                return res
        elif job.get("typecheck", True):
            res["note"] = "tsc is not installed (npm install in bench/gen/eval61/tools): types were not checked"
        if strips:
            res.update(ok=True, cmd=[node, os.path.join(ans, "main.ts")])
        else:
            # an older Node (apt's 18 in WSL) cannot strip types: transpile the same erasable syntax with tsc and run the JavaScript
            out_dir = os.path.join(work, "js")
            rc, out, err = _tool([node, tsc, "--outDir", out_dir, "--target", "es2022", "--module", "esnext", "--moduleResolution", "bundler",
                                  "--rewriteRelativeImportExtensions", "--allowImportingTsExtensions", "--skipLibCheck", "--noCheck",
                                  "--typeRoots", types, "--types", "node", "--erasableSyntaxOnly"] + rel, cwd=ans, env=env)
            if rc != 0 or not os.path.isfile(os.path.join(out_dir, "main.js")):
                res["message"] = harness.truncate("transpile failed:\n" + (out or err), MSG_LIMIT)
            else:
                with open(os.path.join(out_dir, "package.json"), "w") as f:
                    f.write('{"type":"module"}')
                res.update(ok=True, cmd=[node, os.path.join(out_dir, "main.js")])
                res["note"] = f"node cannot strip types here: transpiled with tsc and run as JavaScript ({node})"
    else:
        raise ValueError(lang)
    res["compile_s"] = time.perf_counter() - t0
    return res


# --------------------------------------------------------------------------------------------- the driver

def parse_driver(r):
    try:
        res = json.loads(r["out"].strip().splitlines()[-1])
        if "tests" in res:
            return res
    except (ValueError, IndexError):
        pass
    why = "the test driver did not finish within %d s" % round(r["wall"]) if r["timeout"] else "the test driver produced no result"
    tail = (r["err"] or "").strip()[-600:]
    return {"ok": False, "passed": 0, "total": 0, "tests": [], "driver_error": why + (": " + tail if tail else "")}


def run_driver(job, tdir, cmd, cwd, tag, only=None, wrap=None):
    py = sys.executable
    args = [py, "-X", "utf8", os.path.join(tdir, "tests", "run.py"), "--test-timeout", f"{job['time_s']:g}",
            "--total-timeout", f"{job['total_s']:g}"]
    if only:
        args += ["--only", only]
    args += ["--"]
    as_mb = AS_MB.get(job["lang"], 8192)
    if wrap:
        args += [py, MEASURE, wrap, str(job["mem_mb"]), str(as_mb), "--"]
    args += cmd
    hard = job["total_s"] + 60
    r = harness.run_proc(args, "", hard, job["mem_mb"], cwd=cwd, env={"T61_TAG": tag, "PYTHONUTF8": "1"}, as_mb=as_mb)
    sweep(tag)
    return parse_driver(r), r


def read_records(d):
    out = []
    if os.path.isdir(d):
        for n in sorted(os.listdir(d)):
            if n.endswith(".json"):
                try:
                    with open(os.path.join(d, n)) as f:
                        out.append(json.load(f))
                except (OSError, ValueError):
                    pass
    return out


def evaluate_local(job):
    """job: {lang, task, answer_dir, [prebuilt], time_s, total_s, mem_mb, final, repeat, typecheck, [target_linux]}. Builds and runs
    on this machine (the host, or Linux inside WSL when called by wsl_worker_large.py)."""
    lang, tid = job["lang"], job["task"]
    tdir = task_dir(tid)
    tag = uuid.uuid4().hex
    work = tempfile.mkdtemp(prefix="t61l-")
    ans = os.path.join(work, "answer")
    try:
        if job.get("prebuilt"):
            shutil.copytree(job["prebuilt"], work, dirs_exist_ok=True)
            exe = os.path.join(work, "prog")
            if os.path.exists(exe):
                os.chmod(exe, 0o755)
        else:
            shutil.copytree(job["answer_dir"], ans, ignore=shutil.ignore_patterns("__pycache__", "node_modules", ".git"))
        write_provided(lang, ans)
        b = build(lang, work, ans, job)
        out = {"compiled": b["ok"], "compile_message": harness.scrub(b["message"], work), "compile_s": round(b.get("compile_s", 0.0), 3),
               "binary_bytes": b["binary_bytes"], "note": b["note"], "tests": [], "driver_s": 0.0}
        if not b["ok"]:
            return out
        t0 = time.perf_counter()
        res, raw = run_driver(job, tdir, b["cmd"], ans, tag)
        out["driver_s"] = round(time.perf_counter() - t0, 2)
        out["tests"] = res.get("tests", [])
        if res.get("driver_error"):
            out["driver_error"] = harness.scrub(res["driver_error"], work)
        if job.get("final"):
            out["perf"] = measure_tests(job, tdir, b["cmd"], ans, work, [t["name"] for t in out["tests"] if t["ok"]], tag)
        for t in out["tests"]:
            t["diff"] = harness.scrub(t.get("diff", ""), work)
        return out
    finally:
        sweep(tag)
        shutil.rmtree(work, ignore_errors=True)


def measure_tests(job, tdir, cmd, ans, work, names, tag):
    """Each passing test alone, `repeat` times, behind measure.py: {name: {cpu_s, prog_wall_s, test_ms, peak_mb, procs}}, the best repeat by CPU."""
    perf = {}
    for name in names:
        best = None
        for rep in range(max(1, job.get("repeat", 2))):
            logd = os.path.join(work, "perf", uuid.uuid4().hex[:8])
            res, raw = run_driver(job, tdir, cmd, ans, tag, only=name, wrap=logd)
            mine = [t for t in res.get("tests", []) if t["name"] == name]
            recs = read_records(logd)
            if not mine or not mine[0]["ok"] or not recs:
                best = best or {"failed": True, "why": (mine[0]["diff"][:200] if mine else res.get("driver_error", "no result"))}
                continue
            m = {"cpu_s": round(sum(x["cpu"] for x in recs), 4), "prog_wall_s": round(sum(x["wall"] for x in recs), 4),
                 "test_ms": mine[0]["ms"], "peak_mb": round(max(x["peak_mb"] for x in recs), 2), "procs": len(recs),
                 "shared": len(res.get("tests", [])) > 1}
            if best is None or best.get("failed") or m["cpu_s"] < best["cpu_s"]:
                best = m
        perf[name] = best
    return perf


# --------------------------------------------------------------------------------------------- WSL

def wsl_path(p):
    return harness.wsl_path(p)


def evaluate_wsl(job, host_work=None):
    """Run the job in WSL through wsl_worker_large.py (which calls evaluate_local on Linux)."""
    tmp = tempfile.mkdtemp(prefix="t61w-")
    try:
        jf = os.path.join(tmp, "job.json")
        j = dict(job)
        if j.get("answer_dir"):
            j["answer_dir"] = wsl_path(j["answer_dir"])
        if j.get("prebuilt"):
            j["prebuilt"] = wsl_path(j["prebuilt"])
        with open(jf, "w", encoding="utf-8") as f:
            json.dump(j, f)
        r = subprocess.run(["wsl", "-d", harness.WSL_DISTRO, "-u", "root", "--", "python3", wsl_path(os.path.join(HERE, "wsl_worker_large.py")),
                            wsl_path(jf)], capture_output=True, text=True, encoding="utf-8", errors="replace", timeout=job["total_s"] * (3 + 4 * job.get("final", 0) * job.get("repeat", 2)) + 600)
        try:
            return json.loads(r.stdout.strip().splitlines()[-1])
        except (ValueError, IndexError):
            return {"compiled": False, "compile_message": harness.truncate("WSL runner failed: " + (r.stderr or r.stdout), 800), "compile_s": 0.0,
                    "binary_bytes": 0, "note": "wsl error", "tests": [], "driver_s": 0.0, "driver_error": "wsl worker failed"}
    finally:
        shutil.rmtree(tmp, ignore_errors=True)


def effective_os(lang, os_mode):
    """Where a language runs: Windows hosts run Go and everything with --os wsl in WSL, everything else on the host."""
    if not WIN:
        return "host"
    return "wsl" if (os_mode == "wsl" or lang == "go") else "win"


def evaluate(lang, task, answer_dir, os_mode="win", time_s=TEST_TIMEOUT, total_s=TOTAL_TIMEOUT, mem_mb=MEM_MB, final=False, repeat=2,
             typecheck=True):
    """Full result of one answer directory on one large task (the JSON of check.py --set large)."""
    tid = resolve(task)
    answer_dir = os.path.abspath(answer_dir)
    job = {"lang": lang, "task": tid, "answer_dir": answer_dir, "time_s": time_s, "total_s": total_s, "mem_mb": mem_mb, "final": final,
           "repeat": repeat, "typecheck": typecheck}
    where = effective_os(lang, os_mode)
    host_tmp = None
    if where == "wsl":
        if lang == "siqod":
            # the compiler runs on the host: check, then build an ELF; the worker only runs it
            host_tmp = tempfile.mkdtemp(prefix="t61p-")
            ans = os.path.join(host_tmp, "answer")
            shutil.copytree(answer_dir, ans, ignore=shutil.ignore_patterns("__pycache__"))
            write_provided("siqod", ans)
            pre = build("siqod", host_tmp, ans, dict(job, target_linux=True))
            prog = os.path.join(host_tmp, "prog.exe" if WIN else "prog")
            if not pre["ok"]:
                raw = {"compiled": False, "compile_message": harness.scrub(pre["message"], host_tmp), "compile_s": round(pre.get("compile_s", 0), 3),
                       "binary_bytes": 0, "note": "", "tests": [], "driver_s": 0.0}
            else:
                os.replace(prog, os.path.join(host_tmp, "prog"))
                job["prebuilt"] = host_tmp
                raw = evaluate_wsl(job)
                raw["compile_s"] = round(raw.get("compile_s", 0) + pre.get("compile_s", 0), 3)
                raw["binary_bytes"] = pre["binary_bytes"]
        else:
            raw = evaluate_wsl(job)
        osname = "wsl"
    else:
        raw = evaluate_local(job)
        osname = "windows" if WIN else sys.platform
    if host_tmp:
        shutil.rmtree(host_tmp, ignore_errors=True)
    stats = answer_stats(answer_dir, lang)
    tests = raw["tests"]
    n = len(tests)
    passed = sum(1 for t in tests if t["ok"])
    out = {"set": "large", "task": tid, "lang": lang, "os": osname, "answer": os.path.basename(answer_dir.rstrip("/\\")),
           "compiled": raw["compiled"], "compile_message": raw["compile_message"], "compile_s": raw["compile_s"],
           "binary_bytes": raw["binary_bytes"], "note": raw.get("note", ""), "driver_s": raw.get("driver_s", 0.0),
           "driver_error": raw.get("driver_error", ""), "cases_total": n, "cases_passed": passed,
           "passed": bool(raw["compiled"] and n and passed == n), "per_case": tests, "perf_per_test": raw.get("perf"), **stats}
    out["time_total_s"] = round(sum(t["ms"] for t in tests) / 1000.0, 3)
    if final and raw.get("perf") is not None:
        pp = [p for p in raw["perf"].values() if p and not p.get("failed")]
        out["cpu_total_s"] = round(sum(p["cpu_s"] for p in pp), 4)
        out["peak_mb"] = round(max((p["peak_mb"] for p in pp), default=0.0), 2)
        out["time_max_s"] = round(max((p["test_ms"] for p in pp), default=0) / 1000.0, 3)
        out["time_total_s"] = round(sum(p["test_ms"] for p in pp) / 1000.0, 3)
    else:
        out["cpu_total_s"] = 0.0
        out["peak_mb"] = 0.0
        out["time_max_s"] = round(max((t["ms"] for t in tests), default=0) / 1000.0, 3)
    return out


def toolchain(lang, os_mode="win"):
    """The version string of the toolchain that checks `lang` where it runs."""
    if effective_os(lang, os_mode) != "wsl":
        return harness.toolchain(lang)
    if lang == "siqod":
        return harness.toolchain("siqod").replace("(native build)", "(native build, --target linux, run in WSL)")
    cmd = {"python": "python3 --version", "rust": "rustc --version", "go": "go version",
           "ts": "echo node $(node --version 2>&1)"}[lang]
    rc, out, err = _tool(["wsl", "-d", harness.WSL_DISTRO, "-u", "root", "--", "bash", "-c", "export PATH=$PATH:/root/.cargo/bin; " + cmd], time_s=60)
    s = (out or err).strip().splitlines()
    return (s[0] if s else "unknown") + " (WSL Ubuntu)"


# --------------------------------------------------------------------------------------------- messages

def human_large(result, call_no=None, max_calls=None):
    """The message a solver reads after a check of the large set (compile message, or the failing tests with their diffs)."""
    tag = f" (check {call_no} of {max_calls})" if call_no else ""
    if not result["compiled"]:
        return f"COMPILE ERROR{tag}\n{result['compile_message']}"
    n, p = result["cases_total"], result["cases_passed"]
    if result.get("driver_error"):
        return f"FAIL: the tests could not be run{tag}: {result['driver_error']}"
    if result["passed"]:
        return f"PASS: all {n} tests{tag}"
    lines = [f"FAIL: {p} of {n} tests pass{tag}."]
    bad = [t for t in result["per_case"] if not t["ok"]]
    for t in bad[:SHOWN_FAILS]:
        d = t["diff"] if len(t["diff"]) <= DIFF_LIMIT else t["diff"][:DIFF_LIMIT] + f"\n...[{len(t['diff']) - DIFF_LIMIT} more characters]"
        lines.append(f"FAIL {t['name']}\n{d}")
    if len(bad) > SHOWN_FAILS:
        lines.append("also failing: " + "; ".join(t["name"] for t in bad[SHOWN_FAILS:]))
    return "\n".join(lines)
