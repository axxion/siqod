#!/usr/bin/env python3
"""9.165: what a deny-by-default effect ceiling would refuse (the measurement before the default of 9.119 ships).

For every program of a set the script asks the compiler for the effects that `main` performs, and counts the programs
that a ceiling of `stdio time rand` (plus the arguments) would refuse, by effect, with `env` split into reading the
arguments (`args()`, `arg(n)`) and reading variables, by set and by task family, and classes each refusal legitimate (the
task asked for it) or not.

How the effects are read: a copy of the program gets `pub fn __probe(){ main() }`; `siq check --brief` says, for each
effect `main` performs, `E0440 `__probe` performs `!EFFECT` here`. A script (statements at the top level, as the models
write them) is wrapped in `fn main(){ ... }` first, its declarations kept at the top. Nothing is run.

    python ceiling_cost.py --siq PATH-TO-SIQ --work SCRATCH-DIR [--json OUT.json]
    python ceiling_cost.py --siq PATH-TO-SIQ --work SCRATCH-DIR --ceiling stdio,time,rand,env:args

The second form (9.119) asks the compiler itself: `siq check --effects --json` gives the inferred effects of `main`, and the table says
how many programs of each set a ceiling given as `siq mcp --allow` would refuse, and for which effect. With the ceiling
`stdio,time,rand,env:args` every first attempt passes (the split of `args()` from `env` made that so: 9.165 had measured 150 of 150
refused for `args()` alone).

Sets: `results/*` (the first attempts of the generation benchmark), `eval61_large/*/ref/siqod` (the reference
programs of the 25 larger tasks) and `examples/` (the programs and packages of the repository).
"""
import argparse
import json
import os
import re
import shutil
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
CEILING = {"stdio", "time", "rand"}
DENIED = {"fs", "net", "env", "proc", "ui", "web", "audio", "gpu", "unsafe", "ffi"}
DECL = re.compile(r"^(pub\b|fn\b|struct\b|enum\b|impl\b|trait\b|use\b|const\b|type\b|test\b|prop\b|bench\b|fuzz\b|extern\b|mod\b|@|//)")
# What a task has to say before a refused effect counts as asked for.
ASKED = {
    "fs": re.compile(r"\b(file|files|read from|write to|path|directory|disk|csv|log file|save|load)\b", re.I),
    "net": re.compile(r"\b(http|tcp|socket|server|client|url|network|port|listen|request)\b", re.I),
    "proc": re.compile(r"\b(process|subprocess|spawn|command line tool|shell)\b", re.I),
}


def top_level_chunks(src):
    """The source cut into chunks that each start at bracket depth 0 (a small lexer: strings, interpolations, comments)."""
    lines = src.split("\n")
    depth_after = []
    d = 0
    mode = []  # "str", or ["interp", open braces]
    for line in lines:
        j = 0
        while j < len(line):
            c = line[j]
            if mode and mode[-1] == "str":
                if c == "\\":
                    j += 2
                    continue
                if c == '"':
                    mode.pop()
                elif c == "{":
                    mode.append(["interp", 0])
                j += 1
                continue
            if mode and isinstance(mode[-1], list):
                if c == '"':
                    mode.append("str")
                elif c == "{":
                    mode[-1][1] += 1
                elif c == "}":
                    if mode[-1][1] == 0:
                        mode.pop()
                    else:
                        mode[-1][1] -= 1
                j += 1
                continue
            if line[j : j + 2] == "//":
                break
            if c == "'":
                m = re.match(r"'(\\.|[^\\'])'", line[j:])
                if m:
                    j += m.end()
                    continue
            if c == '"':
                mode.append("str")
            elif c in "{([":
                d += 1
            elif c in "})]":
                d -= 1
            j += 1
        depth_after.append(d)
    chunks, cur = [], []
    for k, line in enumerate(lines):
        if not cur and line.strip() == "":
            continue
        cur.append(line)
        if depth_after[k] == 0:
            chunks.append("\n".join(cur))
            cur = []
    if cur:
        chunks.append("\n".join(cur))
    return chunks


MAIN_HEAD = re.compile(r"^(\s*)(?:pub\s+)?fn\s+main\s*\(([^)]*)\)\s*(->\s*[^!{]+?)?\s*(?:!\w+\s*)*\{", re.M)


def as_program(src):
    """`src` with `fn main` and the probe: a script is wrapped, a program with a `main` only gets the probe. The effects
    `main` declares are dropped from its signature, so that the probe sees what it performs, not what it lists."""
    if MAIN_HEAD.search(src):
        src = MAIN_HEAD.sub(lambda m: f"{m.group(1)}fn main({m.group(2)}){' ' + m.group(3).strip() if m.group(3) else ''}{{", src, count=1)
        return src.rstrip("\n") + "\npub fn __probe(){\nmain()\n}\n"
    decls, stmts = [], []
    for chunk in top_level_chunks(src):
        first = chunk.lstrip().split("\n")[0].strip()
        if first == "" or DECL.match(first):
            decls.append(chunk)
        else:
            stmts.append(chunk)
    if not stmts:
        return None  # a library: nothing starts it
    return "\n".join(decls) + "\nfn main(){\n" + "\n".join(stmts) + "\n}\npub fn __probe(){\nmain()\n}\n"


def effects_of(siq, workdir, target):
    """The effects `main` performs, the other errors `check` found (they may hide effects), from a copy under `workdir`."""
    if os.path.exists(workdir):
        shutil.rmtree(workdir)
    os.makedirs(workdir)
    if os.path.isdir(target):
        shutil.copytree(target, os.path.join(workdir, "p"))
        base = os.path.join(workdir, "p")
        main = None
        for cand in ("src/main.sq", "main.sq"):
            if os.path.exists(os.path.join(base, cand)):
                main = os.path.join(base, cand)
                break
        if main is None:
            return None, ["no main.sq"]
        args = ["check", "--brief"]
        cwd = base
    else:
        base = workdir
        main = os.path.join(workdir, "p.sq")
        shutil.copy(target, main)
        args = ["check", "--brief", "p.sq"]
        cwd = workdir
    with open(main, encoding="utf-8") as f:
        src = f.read()
    program = as_program(src)
    if program is None:
        return None, ["no main"]
    with open(main, "w", encoding="utf-8", newline="\n") as f:
        f.write(program)
    r = subprocess.run([siq] + args, cwd=cwd, capture_output=True, text=True, timeout=300)
    found, others = set(), []
    for line in (r.stdout + r.stderr).splitlines():
        m = re.search(r"E0440 `__probe` performs `!([\w:]+)` here", line)
        if m:
            found.add(m.group(1))
        elif re.search(r"\bE\d{4}\b", line) and "(warning)" not in line:
            others.append(line.strip()[:120])
    return found, others


def env_reason(src):
    uses_args = re.search(r"\barg(s|)\s*\(", src) is not None
    uses_vars = re.search(r"\benv\s*\.\s*(get|data_dir|config_dir|cache_dir)\b", src) is not None
    if uses_vars:
        return "variables"
    if uses_args:
        return "arguments"
    return "library"


def collect():
    sets = {}
    res = os.path.join(HERE, "results")
    for d in sorted(os.listdir(res)):
        p = os.path.join(res, d)
        if os.path.isdir(p):
            sets["results/" + d] = [(f[:-3], os.path.join(p, f), "first attempt") for f in sorted(os.listdir(p)) if f.endswith(".sq")]
    big = os.path.join(HERE, "eval61_large")
    items = []
    for d in sorted(os.listdir(big)):
        ref = os.path.join(big, d, "ref", "siqod")
        if os.path.isdir(ref):
            task = ""
            tm = os.path.join(big, d, "task.md")
            if os.path.exists(tm):
                task = open(tm, encoding="utf-8").read()
            main = os.path.join(ref, "main.sq")
            items.append((d, main if os.path.exists(main) else ref, task))
    sets["eval61_large/ref"] = items
    ex = os.path.join(ROOT, "examples")
    items = []
    for d in sorted(os.listdir(ex)):
        p = os.path.join(ex, d)
        if d.endswith(".sq"):
            items.append((d[:-3], p, "app"))
        elif os.path.isdir(p) and os.path.exists(os.path.join(p, "siq.toml")):
            items.append((d, p, "app"))
    sets["examples"] = items
    corpus = os.path.join(ROOT, "corpus")
    for family in ("tasks", "examples", "library"):
        items = []
        top = os.path.join(corpus, family)
        for dp, _dn, fn in sorted(os.walk(top)):
            for f in sorted(fn):
                if f.endswith(".sq"):
                    path = os.path.join(dp, f)
                    text = open(path, encoding="utf-8").read()
                    m = re.search(r"^//! task:(.*)$", text, re.M)
                    items.append((os.path.relpath(path, corpus).replace(os.sep, "/"), path, m.group(1) if m else ""))
        sets["corpus/" + family] = items
    return sets


def source_of(target):
    if os.path.isfile(target):
        return open(target, encoding="utf-8").read()
    text = ""
    for dp, _dn, fn in os.walk(target):
        for f in fn:
            if f.endswith(".sq"):
                text += open(os.path.join(dp, f), encoding="utf-8").read() + "\n"
    return text


def expand(words):
    """The effects a list of capabilities covers: `io` is its group and `env:args`, `env` covers `env:args`."""
    out = set()
    for w in words:
        if w == "io":
            out |= {"fs", "net", "env", "proc", "time", "rand", "stdio", "env:args"}
        elif w == "env":
            out |= {"env", "env:args"}
        elif w:
            out.add(w)
    return out


def real_effects(siq, workdir, target):
    """The effects of `main` as `siq check --effects --json` infers them, from a copy under `workdir`; None when it does not check."""
    if os.path.exists(workdir):
        shutil.rmtree(workdir)
    os.makedirs(workdir)
    if os.path.isdir(target):
        shutil.copytree(target, os.path.join(workdir, "p"))
        cwd, args = os.path.join(workdir, "p"), ["check", "--effects", "--json"]
    else:
        shutil.copy(target, os.path.join(workdir, "p.sq"))
        cwd, args = workdir, ["check", "--effects", "--json", "p.sq"]
    r = subprocess.run([siq] + args, cwd=cwd, capture_output=True, text=True, timeout=300)
    try:
        entries = json.loads(r.stdout)["entries"]
    except (ValueError, KeyError, TypeError):
        return None
    for e in entries:
        if e["kind"] == "main":
            return {x["effect"] for x in e["effects"]}
    return set()


def ceiling_table(a):
    allowed = expand(a.ceiling.replace(",", " ").split()) | {"panic", "async", "alloc"}
    print(f"ceiling: {' '.join(sorted(allowed - {'panic', 'async', 'alloc'}))}")
    print("set | programs | left out (no main, or does not check) | refused | by effect")
    print("--- | --- | --- | --- | ---")
    refused_first_attempts = 0
    for name, items in collect().items():
        if not items:
            continue
        ok = refused = 0
        by = {}
        for ident, target, task in items:
            effects = real_effects(a.siq, os.path.join(a.work, "w"), target)
            if effects is None:
                continue
            ok += 1
            over = sorted(effects - allowed)
            if over:
                refused += 1
                for e in over:
                    by[e] = by.get(e, 0) + 1
        if name.startswith("results/"):
            refused_first_attempts += refused
        print(f"{name} | {len(items)} | {len(items) - ok} | {refused} | {', '.join(f'{k} {v}' for k, v in sorted(by.items())) or '-'}")
    return 1 if refused_first_attempts else 0


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--siq", required=True)
    ap.add_argument("--work", required=True)
    ap.add_argument("--json")
    ap.add_argument("--ceiling")
    a = ap.parse_args()
    if a.ceiling:
        return ceiling_table(a)
    report = {}
    for name, items in collect().items():
        if not items:
            continue  # a directory of recorded runs with no programs in it
        rows = []
        for ident, target, task in items:
            found, others = effects_of(a.siq, os.path.join(a.work, "w"), target)
            src = source_of(target)
            if found is None:
                rows.append({"id": ident, "unchecked": others})
                continue
            refused = sorted(found & DENIED)
            env = env_reason(src) if "env" in found else ""
            legit = {}
            for e in refused:
                if task == "app":
                    legit[e] = True
                elif task == "first attempt":
                    legit[e] = False
                elif e == "env":
                    legit[e] = False
                else:
                    legit[e] = bool(ASKED.get(e) and ASKED[e].search(task))
            rows.append({"id": ident, "effects": sorted(found), "refused": refused, "env": env, "legit": legit, "other_errors": others[:3], "partial": bool(others)})
        report[name] = rows
    totals = {}
    print("set | programs | refused by the ceiling | by effect (a program counts for each) | env: arguments / variables / library | refused with no effect asked for")
    print("--- | --- | --- | --- | --- | ---")
    for name, rows in report.items():
        # A program that does not check (the teaching examples with errors on purpose) shows no effects it can be held to.
        ok = [r for r in rows if "refused" in r and not r["partial"]]
        refused = [r for r in ok if r["refused"]]
        by = {}
        for r in refused:
            for e in r["refused"]:
                by[e] = by.get(e, 0) + 1
        envs = {k: sum(1 for r in refused if r["env"] == k) for k in ("arguments", "variables", "library")}
        only_args = sum(1 for r in refused if r["refused"] == ["env"] and r["env"] == "arguments")
        after_split = [r for r in ok if [e for e in r["refused"] if not (e == "env" and r["env"] == "arguments")]]
        unfounded = [r for r in after_split if any(not r["legit"].get(e, False) for e in r["refused"] if not (e == "env" and r["env"] == "arguments"))]
        print(f"{name} | {len(rows)} ({len(rows) - len(ok)} left out: no main or check errors) | {len(refused)} (only `args`: {only_args}; with `env:args` split: {len(after_split)}) | {', '.join(f'{k} {v}' for k, v in sorted(by.items())) or '-'} | {envs['arguments']} / {envs['variables']} / {envs['library']} | {len(unfounded)}")
    if a.json:
        with open(a.json, "w", encoding="utf-8") as f:
            json.dump(report, f, indent=1)
    return 0


if __name__ == "__main__":
    sys.exit(main())
