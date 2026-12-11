"""The harness of the solver evaluation. It calls no model; an external agent (or the dry-run scripts) works in a folder
that this script prepares, and every attempt goes through `check`.

    python eval/run.py plan     MODEL [--seed N]        the schedule of MODEL (once): rounds, languages, batches of 20
    python eval/run.py resume   MODEL                   prepare the pending units of the current batch and list them
    python eval/run.py prepare  MODEL TASK LANG         one unit (a task in a language) in the current batch
    python eval/run.py check    WORKDIR                 attempt: compile, run the visible and the hidden cases, feedback
    python eval/run.py siq      WORKDIR topic|api|explain|ctx ...   the Siqod reference tools (Siqod units only)
    python eval/run.py finish   WORKDIR                 close the unit and record its result
    python eval/run.py status   [MODEL]                 progress per batch and language, toolchains

Attempt 1 is the first answer (the primary metric, pass at first try); attempts 2 to 4 are repairs that use only the
feedback printed here. The feedback is the same fixed format for every language. Nothing machine-specific is logged.
See eval/PROTOCOL.md.
"""
import argparse
import json
import os
import random
import re
import shutil
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import common  # noqa: E402
import sandbox  # noqa: E402
from common import EXT, KIT, LANGS, MAX_ATTEMPTS, BATCH  # noqa: E402

TIME_S = float(os.environ.get("EVAL_TIME", "10"))      # per case
MEM_MB = int(os.environ.get("EVAL_MEM", "1024"))
MAX_TIMEOUTS = 2                                       # after two timed-out cases the rest count as failed, unrun
MSG_LIMIT = 1800
DEFAULT_SEED = 2026121101


# ------------------------------------------------------------------------------------------------ toolchains
def siq_path():
    p = os.environ.get("SIQ")
    if p:
        return p
    for c in (os.path.join(KIT, "bin", "siq.exe"), os.path.join(KIT, "bin", "siq")):
        if os.path.exists(c):
            return c
    return shutil.which("siq")


def tool_path(lang):
    if lang == "siqod":
        return siq_path()
    if lang == "python":
        return sys.executable
    return shutil.which({"rust": "rustc", "go": "go"}[lang])


def tool_version(lang):
    p = tool_path(lang)
    if not p:
        return None
    arg = {"siqod": ["--version"], "python": ["--version"], "rust": ["--version"], "go": ["version"]}[lang]
    rc, out, err = sandbox.tool([p] + arg, time_s=30)
    return (out or err).strip().split("\n")[0] if rc == 0 else None


def available_langs():
    return [l for l in LANGS if tool_path(l)]


# ------------------------------------------------------------------------------------------------ files and logs
def now():
    return time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime())


def model_dir(model):
    if not re.fullmatch(r"[A-Za-z0-9._-]+", model):
        raise SystemExit("model name: letters, digits, . _ - only")
    return os.path.join(common.runs_dir(), model)


def log_path(model):
    return os.path.join(model_dir(model), "attempts.jsonl")


def results_path(model):
    return os.path.join(model_dir(model), "results.jsonl")


def read_jsonl(p):
    if not os.path.exists(p):
        return []
    with open(p, encoding="utf-8") as f:
        return [json.loads(l) for l in f if l.strip()]


def append_jsonl(p, rec):
    os.makedirs(os.path.dirname(p), exist_ok=True)
    with open(p, "a", encoding="utf-8", newline="\n") as f:
        f.write(json.dumps(rec, sort_keys=True) + "\n")


def load_schedule(model):
    p = os.path.join(model_dir(model), "schedule.json")
    if not os.path.exists(p):
        raise SystemExit(f"no schedule for {model}: run `plan {model}` first")
    with open(p, encoding="utf-8") as f:
        return json.load(f)


def unit_name(u):
    return f"u{u['idx']:03d}-{u['task']}-{u['lang']}"


def verify_taskset():
    man = common.load_manifest()
    tdir = common.tasks_dir()
    ids = sorted(man["tasks"])
    missing = [i for i in ids if not os.path.isdir(os.path.join(tdir, i))]
    if missing:
        raise SystemExit(f"task folders missing: {missing[:3]} ...")
    h = common.taskset_hash(tdir, ids)
    if h != man["taskset_sha256"]:
        raise SystemExit("the task set does not match eval/manifest.json (sha256 differs): refusing to run")
    return man


# ------------------------------------------------------------------------------------------------ plan
def make_schedule(ids, diffs, langs, seed, model):
    """Rounds: in each round every task appears once; a Latin square gives each task every language once over the
    rounds (stratified by difficulty); the order inside a round is random; the same task is at least BATCH
    positions away from itself in the next round, so it is never in the same batch and never consecutive."""
    rng = random.Random(f"{seed}/{model}")
    L = len(langs)
    group = {}
    for d in sorted(set(diffs.values())):
        ts = sorted(t for t in ids if diffs[t] == d)
        rng.shuffle(ts)
        for k, t in enumerate(ts):
            group[t] = k % L
    n = len(ids)
    need = min(BATCH, max(1, n // 2))      # (smaller task sets, used by the dry runs, get a smaller gap)
    prev = None
    units = []
    for rnd in range(L):
        for _ in range(10000):
            order = list(ids)
            rng.shuffle(order)
            if prev is None:
                break
            pos = {t: i for i, t in enumerate(prev)}
            if all(n + i - pos[t] >= need for i, t in enumerate(order)):
                break
        else:
            raise SystemExit("cannot place the rounds")
        prev = order
        for t in order:
            units.append({"idx": len(units), "task": t, "lang": langs[(group[t] + rnd) % L], "round": rnd, "exposure": rnd + 1,
                          "batch": len(units) // BATCH})
    return units


def cmd_plan(a):
    man = verify_taskset()
    d = model_dir(a.model)
    p = os.path.join(d, "schedule.json")
    if os.path.exists(p):
        raise SystemExit("a schedule exists already; it is part of the record and is never replaced")
    wanted = a.langs.split(",") if a.langs else ["siqod", "python", "rust"]    # Go only when asked for: a missing toolchain must stop the plan, not shrink it
    langs = [l for l in LANGS if l in wanted]
    for l in langs:
        if not tool_path(l):
            raise SystemExit(f"no toolchain for {l} on this machine: the plan is not made (a schedule is never replaced)")
    ids = sorted(man["tasks"])
    if a.tasks:
        ids = [t for t in a.tasks.split(",") if t in man["tasks"]]
    diffs = {t: man["tasks"][t]["difficulty"] for t in ids}
    units = make_schedule(ids, diffs, langs, a.seed, a.model)
    sp = siq_path()
    core = os.path.join(KIT, "spec", "core.md")
    frozen = {"siq_sha256": common.sha256_bytes(open(sp, "rb").read()) if sp and os.path.exists(sp) else None,
              "core_md_sha256": common.sha256_bytes(common.file_lf_bytes(core)) if os.path.exists(core) else None}
    sched = {"model": a.model, "seed": a.seed, "langs": langs, "taskset_sha256": man["taskset_sha256"], "frozen": frozen, "created": now(),
             "subset": bool(a.tasks), "token_counter": common.TOK_COUNTER, "versions": {l: tool_version(l) for l in langs}, "units": units}
    os.makedirs(d, exist_ok=True)
    with open(p, "w", encoding="utf-8", newline="\n") as f:
        json.dump(sched, f, indent=1)
    print(f"planned {len(units)} units ({len(ids)} tasks x {len(langs)} languages: {', '.join(langs)}) in {len(units) // BATCH + bool(len(units) % BATCH)} batches")


def done_set(model):
    return {r["unit"] for r in read_jsonl(results_path(model))}


def current_batch(sched, done):
    for u in sched["units"]:
        if unit_name(u) not in done:
            return u["batch"]
    return None


# ------------------------------------------------------------------------------------------------ prompt
RULES = """You solve one programming task. Work only in your own folder: this one (`{work}`). You write ONE source file,
`{sol}`, in it.

Rules (they are part of the measurement):
- Do not read, list or open anything outside this folder except by the commands named here: no other task folders, no other
  runs, no `eval-private`, no parent folders, no web. Never look at the hidden test cases or at another solution of this
  task in another language; do not carry code from other tasks or from your earlier answers over: write it fresh from the text.
- Your only way to run your program is the check command below. Do not run the compiler or the interpreter yourself.
- Check command: `python eval/run.py check {work}` (run it from the folder that holds `eval/`). It builds `{sol}`, runs it on
  the visible examples and on hidden cases, and prints a short fixed report.
- You have at most {max_checks} checks. The first check is your first answer and it is the score that counts most; after a
  failure you may repair the file using only what the report says (at most {repairs} repairs). Stop at the first `PASS` or
  after the last check. Edit `{sol}` in place: the file as the last check saw it is your answer.
- When you stop, run `python eval/run.py finish {work}` and reply with the single word `DONE`.
- Keep notes about anything in the language description or the compiler messages that was unclear or misleading in
  `FRICTION.md` (outside this task's folder, in your own top folder), but never copy hidden or task content there.

The contract of every task: the program reads standard input (and, when the task says so, files in its current
directory), writes standard output (and the files the task names), and exits with status 0. Text is ASCII. Integers
fit in 64 bits unless the task says otherwise; a value that does not fit is not tested. The output is compared as text
after turning CRLF into LF and dropping trailing whitespace at the very end; nothing else is forgiven (one wrong space
inside a line fails). Each case has {time:g} seconds and {mem} MB.

Language: {langline}
"""

LANGLINE = {
    "siqod": "Siqod, a new language that you do not know from training: the description below is all you have, plus the "
             "reference commands `python eval/run.py siq {work} topic list`, `... topic NAME`, `... api std.NAME`, "
             "`... explain CODE` and `... ctx FILE SYMBOL` (use them only when the description is not enough; every call is recorded). "
             "Source file `solution.sq`; the check builds it natively (`siq build`).",
    "python": "Python 3, standard library only, no packages. Source file `solution.py`, run as `python solution.py`.",
    "rust": "Rust (edition 2021), standard library only, no crates. Source file `solution.rs` with `fn main`, built by `rustc -O`.",
    "go": "Go, standard library only. Source file `solution.go` with `package main`, built by `go build`.",
}


def read_spec():
    for p in (os.path.join(KIT, "spec", "core.md"), os.path.join(KIT, "eval-private", "spec", "core.md")):
        if os.path.exists(p):
            return open(p, encoding="utf-8", newline="").read().replace("\r\n", "\n")
    raise SystemExit("spec/core.md not found (the kit needs a copy of it for the Siqod condition)")


def build_prompt(work_rel, lang, task):
    head = RULES.format(work=work_rel, sol="solution" + EXT[lang], max_checks=MAX_ATTEMPTS, repairs=MAX_ATTEMPTS - 1,
                        time=TIME_S, mem=MEM_MB, langline=LANGLINE[lang].format(work=work_rel))
    doc = ""
    if lang == "siqod":
        doc = "\nThe description of the language (the core layer of the specification):\n\n" + read_spec() + "\n"
    return head + doc + "\nTask:\n\n" + task["prompt"]


def prepare_unit(model, sched, u, force=False):
    man = verify_taskset()
    d = os.path.join(model_dir(model), unit_name(u))
    rel = os.path.relpath(d, KIT).replace("\\", "/") if os.path.abspath(d).startswith(os.path.abspath(KIT)) else unit_name(u)
    if os.path.exists(os.path.join(d, "unit.json")):
        return d, rel
    os.makedirs(d, exist_ok=True)
    task = common.load_task(common.tasks_dir(), u["task"])
    prompt = build_prompt(rel, u["lang"], task)
    with open(os.path.join(d, "PROMPT.md"), "w", encoding="utf-8", newline="\n") as f:
        f.write(prompt)
    with open(os.path.join(d, "unit.json"), "w", encoding="utf-8", newline="\n") as f:
        json.dump({"model": model, **u, "work": rel}, f, indent=1)
    append_jsonl(log_path(model), {"ts": now(), "event": "prepare", "model": model, "unit": unit_name(u), "task": u["task"], "lang": u["lang"],
                                   "round": u["round"], "batch": u["batch"], "prompt_tokens": common.count_tokens(prompt),
                                   "prompt_bytes": len(prompt.encode()), "tok_counter": common.TOK_COUNTER, "forced": bool(force)})
    return d, rel


def find_unit(sched, task, lang):
    for u in sched["units"]:
        if u["task"] == task and u["lang"] == lang:
            return u
    raise SystemExit(f"{task} in {lang} is not in the schedule")


def cmd_prepare(a):
    sched = load_schedule(a.model)
    u = find_unit(sched, a.task, a.lang)
    done = done_set(a.model)
    if unit_name(u) in done:
        raise SystemExit("this unit is finished")
    cb = current_batch(sched, done)
    if u["batch"] != cb and not a.force:
        raise SystemExit(f"this unit belongs to batch {u['batch'] + 1}; the current batch is {cb + 1} (`resume {a.model}` lists it)")
    d, rel = prepare_unit(a.model, sched, u, a.force)
    print(f"prepared {rel}\nread {rel}/PROMPT.md, write {rel}/solution{EXT[u['lang']]}, then `python eval/run.py check {rel}`")


def cmd_resume(a):
    sched = load_schedule(a.model)
    done = done_set(a.model)
    cb = current_batch(sched, done)
    if cb is None:
        print("all units are finished")
        return
    pending = [u for u in sched["units"] if u["batch"] == cb and unit_name(u) not in done]
    print(f"batch {cb + 1} of {sched['units'][-1]['batch'] + 1}: {len(pending)} pending units, do them in this order (one at a time; "
          f"never look at a unit's other-language siblings)")
    for u in pending:
        d, rel = prepare_unit(a.model, sched, u)
        print(f"  {u['idx'] + 1:3d}  {rel}   [{u['lang']}]")
    print("for each: read PROMPT.md, write the solution file, `python eval/run.py check WORKDIR` (up to 4 times), `python eval/run.py finish WORKDIR`")


# ------------------------------------------------------------------------------------------------ checking
def cut(s, n=600):
    s = s.replace("\r\n", "\n")
    if len(s) <= n:
        return s
    return s[:n] + f"\n... ({len(s) - n} more characters)"


def compile_solution(lang, build, work_label):
    """Returns (ok, message, exe). `build` holds a copy of the solution; commands use relative names."""
    sol = "solution" + EXT[lang]
    exe = os.path.join(build, "prog.exe" if sandbox.WIN else "prog")
    if os.path.exists(exe):
        os.remove(exe)
    if lang == "siqod":
        siq = siq_path()
        rc, out, err = sandbox.tool([siq, "check", "--json", sol], cwd=build)
        try:
            recs = json.loads(out)
        except ValueError:
            return False, common.cap_blocks(common.scrub(out + err, build), MSG_LIMIT), None
        diags = [x for r in recs for x in r.get("diagnostics", [])]
        errs = [x for x in diags if x.get("severity") == "error"]
        if errs:
            lines = []
            for x in sorted(diags, key=lambda x: x.get("severity") != "error"):
                x = {k: v for k, v in x.items() if k not in ("explain",)}
                lines.append(json.dumps(x, separators=(",", ":"), sort_keys=True))
            return False, common.cap_blocks(common.scrub("\n".join(lines), build), MSG_LIMIT, sep="\n"), None
        rc, out, err = sandbox.tool([siq, "build", sol, "-o", os.path.basename(exe)], cwd=build)
        if rc != 0 or not os.path.exists(exe):
            return False, common.cap_blocks(common.scrub(out + err, build), MSG_LIMIT), None
        return True, "", exe
    if lang == "python":
        rc, out, err = sandbox.tool([sys.executable, "-X", "utf8", "-m", "py_compile", sol], cwd=build)
        if rc != 0:
            return False, common.cap_blocks(common.scrub(err or out, build), MSG_LIMIT), None
        return True, "", None
    if lang == "rust":
        rc, out, err = sandbox.tool([tool_path("rust"), "-O", "--edition", "2021", "-o", os.path.basename(exe), sol], cwd=build)
        if rc != 0:
            return False, common.cap_blocks(common.scrub(err or out, build), MSG_LIMIT), None
        return True, "", exe
    if lang == "go":
        rc, out, err = sandbox.tool([tool_path("go"), "build", "-o", os.path.basename(exe), sol], cwd=build)
        if rc != 0:
            return False, common.cap_blocks(common.scrub(err or out, build), MSG_LIMIT), None
        return True, "", exe
    raise SystemExit(f"unknown language {lang}")


def run_case(lang, build, exe, case, files_out, case_dir):
    shutil.rmtree(case_dir, ignore_errors=True)
    os.makedirs(case_dir)
    for n, v in case["files"].items():
        with open(os.path.join(case_dir, n), "w", encoding="utf-8", newline="\n") as f:
            f.write(v)
    if lang == "python":
        shutil.copyfile(os.path.join(build, "solution.py"), os.path.join(case_dir, "solution.py"))
        cmd = [sys.executable, "-X", "utf8", "-B", "solution.py"]
    else:
        cmd = [exe]
    r = sandbox.run_proc(cmd, case["stdin"], TIME_S, MEM_MB, cwd=case_dir)
    outs = {}
    for n in files_out:
        p = os.path.join(case_dir, n)
        outs[n] = open(p, encoding="utf-8", errors="replace", newline="").read() if os.path.exists(p) else ""
    r["files"] = outs
    return r


def first_diff(want, got):
    a, b = want.split("\n"), got.split("\n")
    for i in range(max(len(a), len(b))):
        x = a[i] if i < len(a) else "<no line>"
        y = b[i] if i < len(b) else "<no line>"
        if x != y:
            return i + 1
    return 0


def classify(r, ok):
    if ok:
        return "pass"
    if r["timeout"]:
        return "timeout"
    if r["rc"] != 0:
        return "runtime_error"
    return "wrong_output"


def evaluate(lang, build, task):
    """{compile_ok, message, cases: [{ok, cls}], feedback_parts}"""
    ok, msg, exe = compile_solution(lang, build, "")
    if not ok:
        return {"compile_ok": False, "message": msg, "cases": [], "peak_mb": 0.0}
    hidden = task["hidden"]
    nvis = len(task["visible"])
    files_out = hidden.get("files_out", [])
    cases = []
    first_fail_vis = None
    timeouts = 0
    peak = 0.0
    for i, hc in enumerate(hidden["cases"]):
        if timeouts >= MAX_TIMEOUTS:
            cases.append({"ok": False, "cls": "timeout", "skipped": True})
            continue
        r = run_case(lang, build, exe, hc, files_out, os.path.join(build, "case"))
        peak = max(peak, r["peak_mb"])
        dg = common.digest(hidden["salt"], r["out"], r["files"])
        good = r["rc"] == 0 and not r["timeout"] and dg == hc["digest"]
        cls = classify(r, good)
        if r["timeout"]:
            timeouts += 1
        cases.append({"ok": good, "cls": cls})
        if i < nvis and not good and first_fail_vis is None:
            first_fail_vis = (i, r)
    return {"compile_ok": True, "message": "", "cases": cases, "first_fail_vis": first_fail_vis, "peak_mb": peak}


def feedback_text(attempt, unit, ev, task):
    head = f"== check {attempt} of {MAX_ATTEMPTS} (task {unit['task']}, {unit['lang']}) =="
    if not ev["compile_ok"]:
        label = {"siqod": "siq check --json, then siq build", "python": "py_compile", "rust": "rustc", "go": "go build"}[unit["lang"]]
        return f"{head}\nRESULT: COMPILE_ERROR ({label})\n{ev['message']}\n"
    cases = ev["cases"]
    nvis = len(task["visible"])
    vp = sum(1 for c in cases[:nvis] if c["ok"])
    ap = sum(1 for c in cases if c["ok"])
    if ap == len(cases):
        return f"{head}\nRESULT: PASS\nbuild: ok; visible cases {vp} of {nvis}; hidden cases {ap - vp} of {len(cases) - nvis}\n"
    fails = [c["cls"] for c in cases if not c["ok"]]
    kinds = ", ".join(f"{fails.count(k)} {k}" for k in ("wrong_output", "runtime_error", "timeout") if k in fails)
    lines = [head, "RESULT: FAIL", f"build: ok; visible cases {vp} of {nvis}; hidden cases {ap - vp} of {len(cases) - nvis} (their inputs and outputs are not shown); failures: {kinds}"]
    ff = ev.get("first_fail_vis")
    if ff:
        i, r = ff
        vc = task["visible"][i]
        lines.append(f"first failing visible case: example {i + 1}")
        for n, c in sorted(vc["files"].items()):
            lines.append(f"input file `{n}`:\n" + cut(c).rstrip("\n"))
        lines.append("input (stdin):\n" + cut(vc["stdin"]).rstrip("\n") if vc["stdin"] else "input (stdin): (empty)")
        if r["timeout"]:
            lines.append(f"your program did not finish in {TIME_S:g} s")
        else:
            want, got = vc["expected"]["stdout"], common.norm(r["out"])
            lines.append("expected stdout:\n" + cut(want))
            lines.append("your stdout:\n" + cut(got) if got else "your stdout: (empty)")
            if want != got:
                lines.append(f"first difference at line {first_diff(want, got)}")
            for n, w in vc["expected"]["files"].items():
                g = common.norm(r["files"].get(n, ""))
                if w != g:
                    lines.append(f"file `{n}` expected:\n{cut(w)}\nfile `{n}` yours:\n{cut(g) if g else '(missing or empty)'}")
            if r["rc"] != 0:
                lines.append(f"exit status {r['rc']}")
            err = common.scrub(common.tail_lines(r["err"]), "")
            if err:
                lines.append("stderr (last lines):\n" + err)
    return "\n".join(lines) + "\n"


def attempts_of(model, unit):
    return [r for r in read_jsonl(log_path(model)) if r.get("event") == "check" and r["unit"] == unit]


def load_unit(workdir):
    p = os.path.join(workdir, "unit.json")
    if not os.path.exists(p):
        raise SystemExit("not a prepared unit folder (no unit.json)")
    with open(p, encoding="utf-8") as f:
        return json.load(f)


def cmd_check(a):
    work = os.path.abspath(a.workdir)
    u = load_unit(work)
    model, name = u["model"], unit_name(u)
    prev = attempts_of(model, name)
    if os.path.exists(os.path.join(work, ".closed")) or len(prev) >= MAX_ATTEMPTS or any(x["outcome"] == "pass" for x in prev):
        raise SystemExit("this unit is closed (a check passed or all checks are used): run `finish`")      # decided from the log, not only from the marker
    sol = os.path.join(work, "solution" + EXT[u["lang"]])
    if not os.path.exists(sol) or not os.path.getsize(sol):
        raise SystemExit(f"write solution{EXT[u['lang']]} first (this call did not count)")
    verify_taskset()
    task = common.load_task(common.tasks_dir(), u["task"])
    attempt = len(prev) + 1
    build = os.path.join(work, ".build")
    shutil.rmtree(build, ignore_errors=True)
    os.makedirs(build)
    shutil.copyfile(sol, os.path.join(build, "solution" + EXT[u["lang"]]))
    src = open(sol, "rb").read()
    t0 = time.perf_counter()
    ev = evaluate(u["lang"], build, task)
    wall = time.perf_counter() - t0
    fb = common.scrub(feedback_text(attempt, u, ev, task), work, KIT)
    cases = ev["cases"]
    if not ev["compile_ok"]:
        outcome = "compile_error"
    else:
        outcome = "pass" if all(c["ok"] for c in cases) else next(c["cls"] for c in cases if not c["ok"])
    text = src.decode("utf-8", "replace")
    rec = {"ts": now(), "event": "check", "model": model, "unit": name, "task": u["task"], "lang": u["lang"], "attempt": attempt,
           "round": u["round"], "batch": u["batch"], "outcome": outcome, "compile_ok": ev["compile_ok"],
           "visible_pass": sum(1 for c in cases[:len(task["visible"])] if c["ok"]), "visible_total": len(task["visible"]),
           "cases_pass": sum(1 for c in cases if c["ok"]), "cases_total": len(task["hidden"]["cases"]),
           "wall_s": round(wall, 3), "peak_mb": round(ev["peak_mb"], 1), "src_bytes": len(src), "src_tokens": common.count_tokens(text),
           "feedback_tokens": common.count_tokens(fb), "tok_counter": common.TOK_COUNTER, "src_sha256": common.sha256_bytes(src)}
    append_jsonl(log_path(model), rec)
    arch = os.path.join(model_dir(model), "attempts")      # the source and the report of every attempt, to recount tokens and to audit
    os.makedirs(arch, exist_ok=True)
    with open(os.path.join(arch, f"{name}.{attempt}{EXT[u['lang']]}"), "wb") as f:
        f.write(src)
    with open(os.path.join(arch, f"{name}.{attempt}.report.txt"), "w", encoding="utf-8", newline="\n") as f:
        f.write(fb)
    shutil.rmtree(build, ignore_errors=True)
    if outcome == "pass" or attempt >= MAX_ATTEMPTS:
        open(os.path.join(work, ".closed"), "w").write("closed\n")
    print(fb, end="")
    if outcome != "pass" and attempt < MAX_ATTEMPTS:
        print(f"{MAX_ATTEMPTS - attempt} check(s) left. Fix the file and run the check again.")
    elif outcome != "pass":
        print("No checks left. Run `finish`.")
    else:
        print("Run `finish`.")


def cmd_siq(a):
    work = os.path.abspath(a.workdir)
    u = load_unit(work)
    if u["lang"] != "siqod":
        raise SystemExit("the reference tools are for Siqod units only")
    if not a.args or a.args[0] not in ("topic", "api", "explain", "ctx"):
        raise SystemExit("allowed: topic list | topic NAME | api std.NAME | explain CODE | ctx FILE SYMBOL")
    rc, out, err = sandbox.tool([siq_path()] + a.args, cwd=work, time_s=60)
    text = common.scrub(out + err, work, KIT)
    sys.stdout.write(text)
    append_jsonl(log_path(u["model"]), {"ts": now(), "event": "tool", "model": u["model"], "unit": unit_name(u), "task": u["task"],
                                       "lang": "siqod", "cmd": " ".join(a.args[:2]), "out_tokens": common.count_tokens(text),
                                       "tok_counter": common.TOK_COUNTER})


def cmd_finish(a):
    work = os.path.abspath(a.workdir)
    u = load_unit(work)
    model, name = u["model"], unit_name(u)
    if name in done_set(model):
        raise SystemExit("already finished")
    att = attempts_of(model, name)
    ext = EXT[u["lang"]]
    sol = os.path.join(work, "solution" + ext)
    if not att and not a.abandon:
        raise SystemExit("no check was made; make one, or use --abandon (counts as a failure)")
    man = common.load_manifest()["tasks"][u["task"]]
    prep = next((r for r in read_jsonl(log_path(model)) if r.get("event") == "prepare" and r["unit"] == name), {})
    tools = [r for r in read_jsonl(log_path(model)) if r.get("event") == "tool" and r["unit"] == name]
    passed = [x for x in att if x["outcome"] == "pass"]
    cur = common.sha256_bytes(open(sol, "rb").read()) if os.path.exists(sol) else None
    rec = {"event": "result", "ts": now(), "model": model, "unit": name, "task": u["task"], "lang": u["lang"], "difficulty": man["difficulty"],
           "category": man["category"], "round": u["round"], "exposure": u["exposure"], "batch": u["batch"], "attempts": len(att),
           "first_pass": bool(att and att[0]["outcome"] == "pass"), "solved": bool(passed), "solved_at": passed[0]["attempt"] if passed else None,
           "outcomes": [x["outcome"] for x in att], "abandoned": not att, "unchecked_edit": bool(att and cur != att[-1]["src_sha256"]),
           "src_bytes_first": att[0]["src_bytes"] if att else 0, "src_tokens_first": att[0]["src_tokens"] if att else 0,
           "src_tokens_final": att[-1]["src_tokens"] if att else 0, "src_tokens_all": sum(x["src_tokens"] for x in att),
           "feedback_tokens": sum(x["feedback_tokens"] for x in att), "prompt_tokens": prep.get("prompt_tokens", 0),
           "tool_calls": len(tools), "tool_tokens": sum(x["out_tokens"] for x in tools), "check_wall_s": round(sum(x["wall_s"] for x in att), 2),
           "tok_counter": common.TOK_COUNTER}
    rec["repairs_to_green"] = (rec["solved_at"] - 1) if rec["solved"] else None
    fin = os.path.join(model_dir(model), "final")
    os.makedirs(fin, exist_ok=True)
    if os.path.exists(sol):
        shutil.copyfile(sol, os.path.join(fin, name + ext))
    append_jsonl(results_path(model), rec)
    open(os.path.join(work, ".closed"), "w").write("closed\n")
    print(f"finished {name}: {'solved at attempt ' + str(rec['solved_at']) if rec['solved'] else 'not solved'}"
          f"{'; the file was edited after the last check (not graded)' if rec['unchecked_edit'] else ''}")


# ------------------------------------------------------------------------------------------------ status
def cmd_status(a):
    print("toolchains:")
    for l in LANGS:
        v = tool_version(l)
        print(f"  {l:7s} {v if v else 'MISSING (units in this language cannot be planned)'}")
    print(f"token counter: {common.TOK_COUNTER}")
    models = [a.model] if a.model else sorted(d for d in os.listdir(common.runs_dir()) if os.path.isdir(os.path.join(common.runs_dir(), d))) if os.path.isdir(common.runs_dir()) else []
    for m in models:
        if not os.path.exists(os.path.join(model_dir(m), "schedule.json")):
            continue
        s = load_schedule(m)
        done = done_set(m)
        res = read_jsonl(results_path(m))
        nb = s["units"][-1]["batch"] + 1
        print(f"\nmodel {m}: {len(done)} of {len(s['units'])} units finished; languages {', '.join(s['langs'])}; seed {s['seed']}")
        row = []
        for b in range(nb):
            us = [u for u in s["units"] if u["batch"] == b]
            row.append(f"{b + 1}:{sum(1 for u in us if unit_name(u) in done)}/{len(us)}")
        print("  batches " + "  ".join(row))
        for l in s["langs"]:
            rs = [r for r in res if r["lang"] == l]
            print(f"  {l:7s} finished {len(rs):3d}  first-try pass {sum(r['first_pass'] for r in rs):3d}  solved {sum(r['solved'] for r in rs):3d}")
        cb = current_batch(s, done)
        print("  current batch: " + ("none, all done" if cb is None else f"{cb + 1} (`resume {m}` lists it)"))


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = ap.add_subparsers(dest="cmd", required=True)
    p = sub.add_parser("plan")
    p.add_argument("model")
    p.add_argument("--seed", type=int, default=DEFAULT_SEED)
    p.add_argument("--langs", default="")
    p.add_argument("--tasks", default="", help="a comma separated subset of task ids (dry runs only)")
    p = sub.add_parser("resume")
    p.add_argument("model")
    p = sub.add_parser("prepare")
    p.add_argument("model")
    p.add_argument("task")
    p.add_argument("lang", choices=LANGS)
    p.add_argument("--force", action="store_true")
    p = sub.add_parser("check")
    p.add_argument("workdir")
    p = sub.add_parser("siq")
    p.add_argument("workdir")
    p.add_argument("args", nargs=argparse.REMAINDER)
    p = sub.add_parser("finish")
    p.add_argument("workdir")
    p.add_argument("--abandon", action="store_true")
    p = sub.add_parser("status")
    p.add_argument("model", nargs="?")
    a = ap.parse_args()
    {"plan": cmd_plan, "resume": cmd_resume, "prepare": cmd_prepare, "check": cmd_check, "siq": cmd_siq, "finish": cmd_finish,
     "status": cmd_status}[a.cmd](a)


if __name__ == "__main__":
    main()
