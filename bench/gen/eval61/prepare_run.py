"""Set up one solver run: a scratch directory, the prompt and the logs (6.1 phase A, see PROTOCOL.md).

    python prepare_run.py --task 007 --lang python --model sonnet --root D:\\t61runs

creates ROOT/MODEL/LANG/TASK/ with
    work/       the agent's current directory: check.py (and siq.py for Siqod), nothing else
    log/        checks.jsonl, answers/, docs.jsonl (written by check.py and siq.py; the agent has no reason to look)
    prompt.md   the complete first message for the agent (the rules, the language, the spec for Siqod, the task)
    meta.json   what finish_run.py needs (task, language, model, token counts of the parts of the prompt)
and prints the path of the directory. Launch the agent with work/ as its working directory and the text of prompt.md as
its only instruction; when it has stopped run finish_run.py on the directory.

ROOT must be outside the repository (the default is a folder of the temporary directory): the agent must not find
the cases, the references or other answers by walking up from its directory.
"""
import argparse
import json
import os
import sys
import tempfile

import harness

HERE = harness.HERE
MAX_CHECKS = 4

CHECK_WRAPPER = '''"""Check command of this run: `python check.py` checks answer{ext} (no arguments)."""
import subprocess
import sys

sys.exit(subprocess.run([sys.executable, {check!r}, "--task", {task!r}, "--lang", {lang!r}, "--answer", "answer{ext}",
                         "--log", {log!r}, "--max-calls", "{max_calls}"]).returncode)
'''

SIQ_WRAPPER = '''"""Documentation lookups of this run: `python siq.py topic list|NAME`, `api std.NAME`, `explain CODE`, `ctx FILE SYMBOL`."""
import datetime
import json
import subprocess
import sys

ALLOWED = ("topic", "api", "explain", "ctx")
if len(sys.argv) < 2 or sys.argv[1] not in ALLOWED:
    print("Only these commands are available: " + ", ".join(ALLOWED))
    sys.exit(2)
r = subprocess.run([{siq!r}] + sys.argv[1:], capture_output=True, text=True, encoding="utf-8", errors="replace")
out = (r.stdout or "") + (r.stderr or "")
sys.stdout.reconfigure(encoding="utf-8")
print(out, end="")
sys.path.insert(0, {here!r})
import harness
with open({docs!r}, "a", encoding="utf-8") as f:
    f.write(json.dumps({{"ts": datetime.datetime.now().isoformat(timespec="seconds"), "args": sys.argv[1:],
                        "tokens": harness.count_tokens(out), "rc": r.returncode}}) + "\\n")
sys.exit(r.returncode)
'''


def read(path):
    with open(path, encoding="utf-8") as f:
        return f.read().replace("\r\n", "\n")


def build_prompt(lang, task_text, answer):
    t = read(os.path.join(HERE, f"prompt_{lang}.md"))
    spec = read(os.path.join(harness.ROOT, "spec", "core.md")).strip() if lang == "siqod" else ""
    for k, v in (("{{ANSWER}}", answer), ("{{CHECK}}", "python check.py"), ("{{MAX_CHECKS}}", str(MAX_CHECKS)),
                 ("{{MAX_REPAIRS}}", str(MAX_CHECKS - 1)), ("{{SIQ}}", "python siq.py"), ("{{SPEC}}", spec),
                 ("{{TASK}}", task_text.strip())):
        t = t.replace(k, v)
    return t, spec


def prepare(task, lang, model, root):
    text, meta = harness.load_task(task)
    run = os.path.join(root, model, lang, task)
    work, log = os.path.join(run, "work"), os.path.join(run, "log")
    for d in (work, log):
        os.makedirs(d, exist_ok=True)
    ext = harness.EXT[lang]
    prompt, spec = build_prompt(lang, text, "answer" + ext)
    with open(os.path.join(work, "check.py"), "w", encoding="utf-8", newline="\n") as f:
        f.write(CHECK_WRAPPER.format(ext=ext, check=os.path.join(HERE, "check.py"), task=task, lang=lang, log=log,
                                     max_calls=MAX_CHECKS))
    if lang == "siqod":
        with open(os.path.join(work, "siq.py"), "w", encoding="utf-8", newline="\n") as f:
            f.write(SIQ_WRAPPER.format(siq=harness.siq_path(), here=HERE, docs=os.path.join(log, "docs.jsonl")))
    with open(os.path.join(run, "prompt.md"), "w", encoding="utf-8", newline="\n") as f:
        f.write(prompt)
    info = {"task": task, "slug": meta["slug"], "lang": lang, "model": model, "answer": "answer" + ext,
            "max_checks": MAX_CHECKS, "prompt_tokens": harness.count_tokens(prompt),
            "spec_tokens": harness.count_tokens(spec) if spec else 0, "task_tokens": harness.count_tokens(text),
            "work": work, "log": log}
    with open(os.path.join(run, "meta.json"), "w", encoding="utf-8", newline="\n") as f:
        json.dump(info, f, indent=1)
    return run


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--task", required=True)
    ap.add_argument("--lang", required=True, choices=harness.LANGS)
    ap.add_argument("--model", required=True)
    ap.add_argument("--root", default=os.path.join(tempfile.gettempdir(), "t61runs"))
    a = ap.parse_args()
    run = prepare(a.task, a.lang, a.model, os.path.abspath(a.root))
    print(run)


if __name__ == "__main__":
    sys.exit(main())
