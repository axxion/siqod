"""Build the task kit from the author sources. The sources, the references and the plaintext expected outputs are PRIVATE
(eval-private/author, git-excluded); this script contains no task content.

Source format (one or more `*.tasks` files in --src):

    @@ SLOT DIFFICULTY CATEGORY          slot: author number; difficulty: easy|medium|hard; category: a short tag
    ## prompt                            the statement a solver reads (the examples and the I/O rules are added)
    ...
    ## ref                               a standalone Python program: reads stdin and the files in its directory,
    ...                                  writes stdout (and the files named in OUT)
    ## gen                               Python that fills C (a list; the first V cases are the visible examples):
    ...                                  an item is a str (stdin) or a dict(stdin=..., files={name: text}). R is a
                                         seeded random.Random, V defaults to 3, OUT lists the output files to compare.

The expected output of every case is what the Python reference prints, never typed by hand. For each task the kit gets
tasks/ID/prompt.md, visible.json (inputs and expected outputs) and hidden.json (every case, with a salted digest of
the expected output instead of the output itself). IDs are opaque and shuffled, so an ID says nothing about a task.
"""
import argparse
import glob
import json
import os
import random
import re
import shutil
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import common  # noqa: E402
import sandbox  # noqa: E402

DIFFS = ("easy", "medium", "hard")
ID_SEED = "siqod-eval-r14-ids"


def parse_sources(src):
    tasks = []
    for p in sorted(glob.glob(os.path.join(src, "*.tasks"))):
        with open(p, encoding="utf-8", newline="") as f:
            text = f.read().replace("\r\n", "\n")
        for chunk in re.split(r"(?m)^@@ ", text)[1:]:
            head, _, body = chunk.partition("\n")
            slot, diff, cat = head.split()
            sec = {}
            for part in re.split(r"(?m)^## ", "\n" + body)[1:]:
                name, _, content = part.partition("\n")
                sec[name.strip()] = content.strip("\n") + "\n"
            for need in ("prompt", "ref", "gen"):
                if need not in sec:
                    raise SystemExit(f"slot {slot}: section {need} missing")
            if diff not in DIFFS:
                raise SystemExit(f"slot {slot}: bad difficulty {diff}")
            tasks.append({"slot": int(slot), "diff": diff, "cat": cat, **sec, "file": os.path.basename(p)})
    slots = [t["slot"] for t in tasks]
    if len(set(slots)) != len(slots):
        raise SystemExit("duplicate slots")
    return sorted(tasks, key=lambda t: t["slot"])


def gen_cases(t):
    ns = {"R": random.Random(t["slot"] * 7919 + 13), "C": [], "OUT": [], "V": 3, "random": random}
    import string
    ns["string"] = string
    exec(compile(t["gen"], f"gen-{t['slot']}", "exec"), ns)
    cases = []
    for c in ns["C"]:
        if isinstance(c, str):
            c = {"stdin": c, "files": {}}
        else:
            c = {"stdin": c.get("stdin", ""), "files": dict(c.get("files", {}))}
        cases.append(c)
    return cases, list(ns["OUT"]), int(ns["V"])


def run_batch(code, cases, out_files, tmp, time_s=120):
    """All the cases of one reference in one Python process (see refrunner.py); None if it did not finish in time."""
    d = os.path.join(tmp, "batch")
    shutil.rmtree(d, ignore_errors=True)
    os.makedirs(d)
    job = json.dumps({"code": code, "cases": cases, "out_files": out_files, "dir": d})
    r = sandbox.run_proc([sys.executable, "-X", "utf8", os.path.join(HERE, "refrunner.py")], job, time_s, 2048, cwd=d)
    if r["timeout"] or r["rc"] != 0:
        print(r["err"][-300:])
        return None
    return json.loads(r["out"])


def fence(text):
    return "```text\n" + (text if text.endswith("\n") or not text else text + "\n") + "```\n"


def examples_text(visible):
    parts = ["Examples\n"]
    for i, v in enumerate(visible, 1):
        parts.append(f"Example {i}")
        for n, c in sorted(v["files"].items()):
            parts.append(f"file `{n}`:\n" + fence(c))
        parts.append("stdin:\n" + (fence(v["stdin"]) if v["stdin"] else "(empty)\n"))
        parts.append("expected stdout:\n" + (fence(v["expected"]["stdout"]) if v["expected"]["stdout"].strip() else "(empty)\n"))
        for n, c in sorted(v["expected"]["files"].items()):
            parts.append(f"expected file `{n}`:\n" + fence(c))
    return "\n".join(parts)


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--src", required=True)
    ap.add_argument("--out", required=True, help="eval-private folder (author/ and tasks/ are written)")
    ap.add_argument("--manifest", default=os.path.join(HERE, "manifest.json"))
    ap.add_argument("--expect", type=int, default=0, help="the number of tasks the set must have")
    ap.add_argument("--alt", default="", help="a folder with sNNN.sq and sNNN.rs second references (NNN = the slot), copied beside the Python ones")
    ap.add_argument("--fixtures", action="store_true", help="a public fixture set: no id shuffling, skip the size rules")
    ap.add_argument("--prefix", default="q", help="the letter of the task ids (default q; a later run of new tasks uses another, so an id never names two tasks)")
    ap.add_argument("--id-seed", default=ID_SEED, help="the seed of the id shuffle and of the salts (default: the one of run 1; a new task set takes its own)")
    a = ap.parse_args()
    a.out, a.manifest, a.src = os.path.abspath(a.out), os.path.abspath(a.manifest), os.path.abspath(a.src)
    tasks = parse_sources(a.src)
    if a.expect and len(tasks) != a.expect:
        raise SystemExit(f"{len(tasks)} tasks, expected {a.expect}")
    author = os.path.join(a.out, "author")
    tdir = os.path.join(a.out, "tasks")
    tmp = os.path.join(author, ".tmp")
    for d in (os.path.join(author, "ref"), os.path.join(author, "expected")):
        shutil.rmtree(d, ignore_errors=True)
        os.makedirs(d)
    shutil.rmtree(tdir, ignore_errors=True)
    os.makedirs(tdir)
    os.makedirs(tmp, exist_ok=True)

    order = list(range(len(tasks)))
    if not a.fixtures:
        random.Random(a.id_seed).shuffle(order)
    ids = {}
    for rank, idx in enumerate(order):
        ids[tasks[idx]["slot"]] = "%s%03d" % (a.prefix, rank + 1) if not a.fixtures else "f%02d" % tasks[idx]["slot"]
    manifest = {"format": 1, "tasks": {}}
    problems = []
    for t in tasks:
        tid = ids[t["slot"]]
        cases, outf, nvis = gen_cases(t)
        if not 2 <= nvis <= 3:
            problems.append(f"slot {t['slot']}: {nvis} visible cases")
        uniq, seen_k = [], set()
        for c in cases:                      # random cases may repeat an earlier one: keep the first
            k = json.dumps(c, sort_keys=True)
            if k not in seen_k:
                seen_k.add(k)
                uniq.append(c)
        cases = uniq
        refpath = os.path.join(author, "ref", tid + ".py")
        with open(refpath, "w", encoding="utf-8", newline="\n") as f:
            f.write(t["ref"])
        for ext in (".sq", ".rs", ".go"):
            alt = os.path.join(a.alt, "s%03d%s" % (t["slot"], ext)) if a.alt else ""
            if alt and os.path.exists(alt):
                shutil.copyfile(alt, os.path.join(author, "ref", tid + ext))
        salt = common.sha256_bytes(f"{a.id_seed}/{tid}".encode())[:16]
        vis, hid, seen = [], [], set()
        plain = []
        if not a.fixtures and not (8 <= len(cases) <= 20):
            problems.append(f"slot {t['slot']}: {len(cases)} cases (need 8 to 20)")
        res = run_batch(t["ref"], cases, outf, tmp)
        res2 = run_batch(t["ref"], cases, outf, tmp)          # the same again: the reference must be deterministic
        if res is None or res2 is None:
            problems.append(f"slot {t['slot']}: the reference did not finish (a case loops?)")
            continue
        if res != res2:
            problems.append(f"slot {t['slot']}: reference is not deterministic")
        for i, c in enumerate(cases):
            for text in [c["stdin"]] + list(c["files"].values()):
                if not text.isascii():
                    problems.append(f"slot {t['slot']}: non-ASCII input in case {i + 1}")
            r = res[i]
            outs = r["files"]
            if r["err"]:
                problems.append(f"slot {t['slot']} case {i + 1}: reference failed: {r['err'][-200:]}")
                continue
            if not r["out"].isascii():
                problems.append(f"slot {t['slot']}: non-ASCII output in case {i + 1}")
            exp = {"stdout": common.norm(r["out"]), "files": {k: common.norm(v) for k, v in outs.items()}}
            seen.add(json.dumps(exp, sort_keys=True))
            plain.append({"stdin": c["stdin"], "files": c["files"], "expected": exp})
            hid.append({"stdin": c["stdin"], "files": c["files"], "digest": common.digest(salt, r["out"], outs)})
            if i < nvis:
                vis.append(plain[-1])
        if len(seen) < 2:
            problems.append(f"slot {t['slot']}: all expected outputs are equal")
        prompt = t["prompt"].rstrip("\n") + "\n\n" + examples_text(vis)
        if not a.fixtures and len(prompt.split()) > 900:
            problems.append(f"slot {t['slot']}: prompt of {len(prompt.split())} words")
        td = os.path.join(tdir, tid)
        os.makedirs(td)
        for n, content in (("prompt.md", prompt), ("visible.json", json.dumps(vis, indent=1, ensure_ascii=True) + "\n"),
                           ("hidden.json", json.dumps({"salt": salt, "files_out": outf, "cases": hid}, indent=1, ensure_ascii=True) + "\n")):
            with open(os.path.join(td, n), "w", encoding="utf-8", newline="\n") as f:
                f.write(content)
        with open(os.path.join(author, "expected", tid + ".json"), "w", encoding="utf-8", newline="\n") as f:
            json.dump({"slot": t["slot"], "cases": plain}, f, indent=1)
        manifest["tasks"][tid] = {"difficulty": t["diff"], "category": t["cat"], "cases": len(cases), "visible": nvis,
                                  "sha256": common.task_hash(td)}
    if problems:
        print("\n".join(problems[:40]))
        raise SystemExit(f"{len(problems)} problems")
    with open(os.path.join(author, "map.json"), "w", encoding="utf-8", newline="\n") as f:
        json.dump({str(k): v for k, v in sorted(ids.items())}, f, indent=1)
    manifest["taskset_sha256"] = common.taskset_hash(tdir, list(manifest["tasks"]))
    manifest["note"] = "task prompts and hidden vectors are private; this file holds only ids, difficulty, category tags and hashes"
    with open(a.manifest, "w", encoding="utf-8", newline="\n") as f:
        json.dump(manifest, f, indent=1, sort_keys=True)
        f.write("\n")
    shutil.rmtree(tmp, ignore_errors=True)
    diffs = {d: sum(1 for v in manifest["tasks"].values() if v["difficulty"] == d) for d in DIFFS}
    print(f"built {len(tasks)} tasks {diffs}; task-set sha256 {manifest['taskset_sha256']}")


if __name__ == "__main__":
    main()
