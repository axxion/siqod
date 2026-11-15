"""Token cost of the layers of the specification, offline (no model is called).

    python spec_tokens.py [--json]

Counts with tiktoken `cl100k_base` (the count of `tokens.py` and `eval.md`) the core (`spec/core.md`), the full
reference (`spec/siqod.llms.md`) and every topic sheet (`spec/topics/*.md`), then compares what a model reads for
the 25 tasks of the pilot (`results/pilot25-*`): the prompt with the full reference against the prompt with the core,
and which library names the pilot's own solutions and the 100 reference programs use that the core lacks (they
would send a model to a topic sheet). The cost of a real run is measured by 6.1; this is the part that needs no model.
"""

import glob
import json
import os
import re
import sys

import tiktoken

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.normpath(os.path.join(HERE, "..", ".."))
ENC = tiktoken.get_encoding("cl100k_base")


def read(path):
    with open(path, encoding="utf8") as f:
        return f.read().replace("\r\n", "\n")


def tokens(text):
    return len(ENC.encode(text))


def names_of(source):
    """Method names (`.name`) and called names (`name(`) of a program, without string contents."""
    source = re.sub(r'"(?:[^"\\]|\\.)*"', '""', source)
    out = set(re.findall(r"\.([a-z_][a-z0-9_]*)", source))
    out |= set(re.findall(r"(?<![.\w])([a-z_][a-z0-9_]*)\(", source))
    return {n for n in out if len(n) > 1}


def words(text):
    return set(re.findall(r"[A-Za-z0-9_]+", text))


def main():
    core = read(os.path.join(ROOT, "spec", "core.md"))
    full = read(os.path.join(ROOT, "spec", "siqod.llms.md"))
    sheets = {os.path.basename(p)[:-3]: read(p) for p in sorted(glob.glob(os.path.join(ROOT, "spec", "topics", "*.md")))}
    report = {"core": {"chars": len(core), "tokens": tokens(core)}, "full": {"chars": len(full), "tokens": tokens(full)}, "topics": {k: {"chars": len(v), "tokens": tokens(v)} for k, v in sheets.items()}}
    prompt = read(os.path.join(HERE, "prompt.md"))

    def prompt_tokens(reference, task):
        return tokens(prompt.replace("{language}", "Siqod").replace("{reference}", reference).replace("{task}", task))

    # The 25 tasks of the pilot: what the first message costs with each layer.
    solved = sorted(glob.glob(os.path.join(HERE, "results", "pilot25-2026-10-12", "*.sq")))
    rows = []
    lib_full = words(full[full.find("## Standard library"):])
    core_words = words(core)
    pilot_missing = set()
    for path in solved:
        tid = os.path.basename(path)[:-3]
        task = read(os.path.join(HERE, "tasks", tid, "task.md")) if os.path.exists(os.path.join(HERE, "tasks", tid, "task.md")) else ""
        rows.append((tid, prompt_tokens(full, task), prompt_tokens(core, task)))
        pilot_missing |= {n for n in names_of(read(path)) if n in lib_full and n not in core_words}
    ref_missing = set()
    for path in sorted(glob.glob(os.path.join(HERE, "reference", "siqod", "*.sq"))):
        ref_missing |= {n for n in names_of(read(path)) if n in lib_full and n not in core_words}
    n = max(1, len(rows))
    report["pilot"] = {
        "tasks": len(rows),
        "prompt_tokens_full": round(sum(r[1] for r in rows) / n, 1),
        "prompt_tokens_core": round(sum(r[2] for r in rows) / n, 1),
        "names_the_core_lacks": sorted(pilot_missing),
    }
    report["references_names_the_core_lacks"] = sorted(ref_missing)
    if "--json" in sys.argv:
        print(json.dumps(report, indent=2))
        return
    print(f"{'layer':<14}{'chars':>8}{'tokens':>8}")
    print(f"{'core':<14}{report['core']['chars']:>8}{report['core']['tokens']:>8}")
    print(f"{'full':<14}{report['full']['chars']:>8}{report['full']['tokens']:>8}")
    for k, v in report["topics"].items():
        print(f"{'topic ' + k:<14}{v['chars']:>8}{v['tokens']:>8}")
    p = report["pilot"]
    print(f"\npilot ({p['tasks']} tasks), first message: {p['prompt_tokens_full']} tokens with the full reference, {p['prompt_tokens_core']} with the core")
    print("names in the pilot solutions that the core lacks:", p["names_the_core_lacks"] or "none")
    print("names in the 100 references that the core lacks:", report["references_names_the_core_lacks"] or "none")


if __name__ == "__main__":
    main()
