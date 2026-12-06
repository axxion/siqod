"""The repair loop, measured without a model (6.2d): how often `siq fix` alone repairs a failing program.

    python repair_loop.py --siq PATH/TO/siq [--programs corpus/tasks corpus/library] [--seed N]
                          [--keep DIR] [--failing DIR] [--json FILE] [--limit N]

Failing programs come from `--failing DIR` (a directory of `.sq` files that do not compile, for example the fuzz
corpus or a model run's first answers) or, without it, from mutating the verified programs of `corpus/`: each
mutation operator damages a program once, in the way models do (`&&` for `and`, `;` at the end of a line, `.length()`
for `.len()`, an integer where a float is wanted, a dropped brace, a dropped `?`, ...), at a place picked by a seeded
random generator, so the same seed gives the same programs. A mutant that still compiles is dropped.

For every failing program the script runs `siq check --json`, then `siq fix` once (the safe patches) and
`siq fix --all` once (guesses too) on copies, and checks the result again. A repair loop meets the first error first,
so the report is per code of the first error: how many programs, how often that diagnostic offers a fix, how often one
`siq fix` leaves a program that compiles, how often `--all` does, how often the code is gone but others remain, and
how often the program is no better. Codes whose fix never helps are the ones to give better messages.

`--holes` (7.10) adds two mutation operators that leave a patch with placeholders (a call with its last argument dropped,
a struct literal with its last field dropped) and a second report on the failing programs whose diagnostics all carry
`holes`: `siq fix --all` writes the placeholders, a scripted filler gives each hole the default of its type (`0`, `0.0`,
`false`, `""`; a type it does not know stays `todo()`), and the report counts the programs that compile, that run to the
same output as the program they were made from, and that still hold a `todo()`. The oracle is the original program's output.
"""

import argparse
import collections
import json
import os
import random
import re
import shutil
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.normpath(os.path.join(HERE, "..", ".."))
STRING = re.compile(r'"(?:[^"\\]|\\.)*"')


def code_lines(text):
    """(index, line) of the lines that are code: not the `//!` header and not comments."""
    return [(i, l) for i, l in enumerate(text.split("\n")) if l.strip() and not l.lstrip().startswith("//")]


def replace_at(text, line_no, new_line):
    lines = text.split("\n")
    lines[line_no] = new_line
    return "\n".join(lines)


def outside_strings(line):
    """The line with the contents of its strings blanked, so patterns do not match inside text."""
    return STRING.sub(lambda m: '"' + " " * (len(m.group(0)) - 2) + '"', line)


def regex_op(pattern, repl, flags=0):
    """An operator replacing one match (picked at random) of `pattern` outside strings."""
    rx = re.compile(pattern, flags)

    def op(text, rng):
        sites = []
        for i, line in code_lines(text):
            masked = outside_strings(line)
            for m in rx.finditer(masked):
                sites.append((i, m.start(), m.end(), m))
        if not sites:
            return None
        i, a, b, m = rng.choice(sites)
        line = text.split("\n")[i]
        return replace_at(text, i, line[:a] + m.expand(repl) + line[b:])

    return op


def semicolon(text, rng):
    sites = [i for i, l in code_lines(text) if re.search(r"[\w)\]\"]$", l) and not l.startswith("use ")]
    if not sites:
        return None
    i = rng.choice(sites)
    return replace_at(text, i, text.split("\n")[i] + ";")


def typo(text, rng):
    sites = []
    for i, line in code_lines(text):
        for m in re.finditer(r"\b([a-z][a-z_]{4,})\(", outside_strings(line)):
            sites.append((i, m.start(1), m.end(1)))
    if not sites:
        return None
    i, a, b = rng.choice(sites)
    line = text.split("\n")[i]
    k = a + 1 + rng.randrange(b - a - 2)
    return replace_at(text, i, line[:k] + line[k + 1:])


def drop_char(char):
    def op(text, rng):
        sites = []
        for i, line in code_lines(text):
            for k, c in enumerate(outside_strings(line)):
                if c == char:
                    sites.append((i, k))
        if not sites:
            return None
        i, k = rng.choice(sites)
        line = text.split("\n")[i]
        return replace_at(text, i, line[:k] + line[k + 1:])

    return op


def duplicate_let(text, rng):
    sites = [i for i, l in code_lines(text) if re.match(r"let \w+\s*=", l) and not l.rstrip().endswith("{")]
    if not sites:
        return None
    i = rng.choice(sites)
    lines = text.split("\n")
    lines.insert(i + 1, lines[i])
    return "\n".join(lines)


def drop_use(text, rng):
    sites = [i for i, l in code_lines(text) if l.startswith("use std.")]
    if not sites:
        return None
    lines = text.split("\n")
    del lines[rng.choice(sites)]
    return "\n".join(lines)


def drop_arm(text, rng):
    sites = [i for i, l in code_lines(text) if re.match(r"^[A-Z]\w*(\(.*\)|\{.*\})?=>[^{]*$", l)]
    if not sites:
        return None
    lines = text.split("\n")
    del lines[rng.choice(sites)]
    return "\n".join(lines)


def var_to_let(text, rng):
    sites = [i for i, l in code_lines(text) if l.startswith("var ")]
    if not sites:
        return None
    i = rng.choice(sites)
    line = text.split("\n")[i]
    return replace_at(text, i, "let " + line[4:])


def wrong_return(text, rng):
    sites = [(i, m.start(), m.end()) for i, l in code_lines(text) for m in re.finditer(r"->(Int|Str|Bool)\b", outside_strings(l))]
    if not sites:
        return None
    i, a, b = rng.choice(sites)
    line = text.split("\n")[i]
    old = line[a + 2:b]
    new = {"Int": "Str", "Str": "Int", "Bool": "Int"}[old]
    return replace_at(text, i, line[:a] + "->" + new + line[b:])


def drop_mut_arg(text, rng):
    return regex_op(r"\(mut ", "(")(text, rng)


def drop_mut_param(text, rng):
    return regex_op(r"\bmut (\w+:)", r"\1")(text, rng)


def int_for_float(text, rng):
    return regex_op(r"\b(\d+)\.0\b", r"\1")(text, rng)


def float_for_int(text, rng):
    return regex_op(r"(?<![\w.])(\d+)(?![\w.])", r"\1.5")(text, rng)


OPERATORS = [
    ("and_as_ampamp", regex_op(r"\band\b", "&&")),
    ("or_as_pipepipe", regex_op(r"\bor\b", "||")),
    ("not_as_bang", regex_op(r"\bnot (\w)", r"!\1")),
    ("semicolon", semicolon),
    ("typo_in_call", typo),
    ("int_for_float", int_for_float),
    ("float_for_int", float_for_int),
    ("drop_mut_arg", drop_mut_arg),
    ("drop_mut_param", drop_mut_param),
    ("drop_close_brace", drop_char("}")),
    ("drop_close_paren", drop_char(")")),
    ("drop_open_brace", drop_char("{")),
    ("duplicate_let", duplicate_let),
    ("drop_use", drop_use),
    ("drop_match_arm", drop_arm),
    ("var_to_let", var_to_let),
    ("drop_question", regex_op(r"\)\?", ")")),
    ("wrong_return_type", wrong_return),
    ("len_as_length", regex_op(r"\.len\(\)", ".length()")),
    ("push_as_append", regex_op(r"\.push\(", ".append(")),
    ("to_string", regex_op(r"\.sum\(\)", ".to_string()")),
    ("elif", regex_op(r"else if\b", "elif")),
    ("True", regex_op(r"\btrue\b", "True")),
    ("assign_in_condition", regex_op(r"\bif (\w+)==", r"if \1=")),
    ("for_pair", regex_op(r"for (\w+) in (\w+)\.enumerate\(\)", r"for i, \1 in \2")),
    ("drop_effect", regex_op(r"!(io|fs|net|async|time|env|panic)\b", "")),
    ("unwrap_none", regex_op(r"\.unwrap_or\(([^()]*)\)", ".unwrap()")),
]


HOLE_OPERATORS = [
    ("drop_last_arg", regex_op(r"\b([a-z_]\w*\((?:[^()\"]*?))(?:, )?[^(),\"]+\)", r"\1)")),
    ("drop_last_field", regex_op(r"\b([A-Z]\w*) \{([^{}\"]*?), \w+: [^{},\"]+\}", r"\1 {\2}")),
]
DEFAULTS = {"Int": "0", "Float": "0.0", "Bool": "false", "Str": '""'}


def fill_defaults(text, holes):
    """The holes (in the order of the placeholders in `text`) filled by the default of their type, and how many were left."""
    parts = text.split("todo()")
    if len(parts) - 1 != len(holes):
        return None, 0
    out = parts[0]
    left = 0
    for h, rest in zip(holes, parts[1:]):
        d = DEFAULTS.get(h["ty"])
        if d is None:
            d = "todo()"
            left += 1
        out += d + rest
    return out, left


def run_text(siq, path):
    p = subprocess.run([siq, "run", path], capture_output=True, text=True, encoding="utf8", timeout=60)
    return p.returncode, p.stdout


def siq_json(siq, files):
    """`siq check --json` over files: {file: [diagnostic, ...]} (checked in batches)."""
    result = {}
    for k in range(0, len(files), 25):
        batch = files[k:k + 25]
        p = subprocess.run([siq, "check", "--json"] + batch, capture_output=True, text=True, encoding="utf8")
        try:
            items = json.loads(p.stdout)
        except ValueError:
            # A batch that does not parse as JSON (a crash): check one by one to find which file.
            items = []
            for f in batch:
                q = subprocess.run([siq, "check", "--json", f], capture_output=True, text=True, encoding="utf8")
                try:
                    items.extend(json.loads(q.stdout))
                except ValueError:
                    items.append({"file": f, "errors": -1, "diagnostics": [{"code": "CRASH", "severity": "error", "msg": q.stderr[:200]}]})
        for it in items:
            name = os.path.basename(it["file"])
            result[name] = [d for d in it.get("diagnostics", []) if d.get("severity") == "error"] if it.get("errors", 0) != 0 else []
    return result


def siq_fix(siq, files, all_):
    for k in range(0, len(files), 25):
        subprocess.run([siq, "fix"] + (["--all"] if all_ else []) + files[k:k + 25], capture_output=True, text=True, encoding="utf8")


def make_mutants(programs, seed, out_dir, limit, ops=None):
    ops = ops or OPERATORS
    rng = random.Random(seed)
    files = []
    for d in programs:
        for name in sorted(os.listdir(d)):
            if not name.endswith(".sq"):
                continue
            with open(os.path.join(d, name), encoding="utf8", newline="") as f:
                text = f.read().replace("\r\n", "\n")
            body = "\n".join(l for l in text.split("\n") if not l.startswith("//!"))
            for op_name, op in ops:
                mutant = op(body, rng)
                if mutant is None or mutant == body:
                    continue
                path = os.path.join(out_dir, f"{name[:-3]}.{op_name}.sq")
                with open(path, "w", encoding="utf8", newline="\n") as f:
                    f.write(mutant)
                files.append(path)
    if limit and len(files) > limit:
        rng.shuffle(files)
        for extra in files[limit:]:
            os.remove(extra)
        files = sorted(files[:limit])
    return files


def report_holes(siq, work, failing, before, programs):
    """The scripted filler on the programs whose diagnostics all carry holes (7.10)."""
    originals = {}
    for d in programs:
        for name in os.listdir(d):
            if name.endswith(".sq"):
                originals[name[:-3]] = os.path.join(d, name)
    filled = os.path.join(work, "filled")
    shutil.rmtree(filled, ignore_errors=True)
    os.makedirs(filled)
    n = {"programs": 0, "holes": 0, "first_has_holes": 0, "compiles": 0, "same_output": 0, "still_todo": 0, "unmatched": 0}
    for f in failing:
        name = os.path.basename(f)
        diags = before[name]
        if diags[0].get("holes"):
            n["first_has_holes"] += 1
        if not all(d.get("holes") for d in diags):
            continue
        holes = []
        for d in diags:
            for h in d["holes"]:
                holes.append((d["fix"][h["fix"]]["offset"] + h["at"], h))
        holes = [h for _, h in sorted(holes, key=lambda x: x[0])]
        n["programs"] += 1
        n["holes"] += len(holes)
        path = os.path.join(filled, name)
        shutil.copy(f, path)
        siq_fix(siq, [path], True)
        with open(path, encoding="utf8", newline="") as fh:
            text = fh.read()
        text, left = fill_defaults(text, holes)
        if text is None:
            n["unmatched"] += 1
            continue
        with open(path, "w", encoding="utf8", newline="\n") as fh:
            fh.write(text)
        if left:
            n["still_todo"] += 1
        if siq_json(siq, [path]).get(name):
            continue
        n["compiles"] += 1
        base = originals.get(name.split(".")[0])
        if base:
            try:
                if run_text(siq, base) == run_text(siq, path):
                    n["same_output"] += 1
            except subprocess.TimeoutExpired:
                pass
    print(f"\nholes: {n['first_has_holes']} of {len(failing)} failing programs have holes in their first error; "
          f"{n['programs']} have them in every error ({n['holes']} holes): scripted filler by type compiles {n['compiles']}, "
          f"runs to the original output {n['same_output']}, {n['still_todo']} keep a todo(), {n['unmatched']} unmatched")


def main():
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--siq", required=True)
    ap.add_argument("--programs", nargs="*", default=[os.path.join(ROOT, "corpus", "tasks"), os.path.join(ROOT, "corpus", "library")])
    ap.add_argument("--failing", help="a directory of failing programs instead of mutants of --programs")
    ap.add_argument("--seed", type=int, default=1)
    ap.add_argument("--limit", type=int, default=0, help="at most this many programs (a seeded sample)")
    ap.add_argument("--keep", help="keep the working files in this directory")
    ap.add_argument("--json", help="write the report as JSON")
    ap.add_argument("--holes", action="store_true", help="also mutate into patches with placeholders and report a scripted filler")
    args = ap.parse_args()
    siq = os.path.abspath(args.siq)
    work = args.keep or tempfile.mkdtemp(prefix="siq-repair-")
    os.makedirs(work, exist_ok=True)
    orig = os.path.join(work, "failing")
    safe = os.path.join(work, "after-fix")
    full = os.path.join(work, "after-fix-all")
    for d in (orig, safe, full):
        shutil.rmtree(d, ignore_errors=True)
        os.makedirs(d)
    if args.failing:
        for name in sorted(os.listdir(args.failing)):
            if name.endswith(".sq"):
                shutil.copy(os.path.join(args.failing, name), os.path.join(orig, name))
        candidates = [os.path.join(orig, n) for n in sorted(os.listdir(orig))]
    else:
        candidates = make_mutants(args.programs, args.seed, orig, args.limit, OPERATORS + HOLE_OPERATORS if args.holes else None)
    before = siq_json(siq, candidates)
    failing = [f for f in candidates if before.get(os.path.basename(f))]
    # The same programs, fixed once, on copies.
    for f in failing:
        shutil.copy(f, os.path.join(safe, os.path.basename(f)))
        shutil.copy(f, os.path.join(full, os.path.basename(f)))
    safe_files = [os.path.join(safe, os.path.basename(f)) for f in failing]
    full_files = [os.path.join(full, os.path.basename(f)) for f in failing]
    siq_fix(siq, safe_files, False)
    siq_fix(siq, full_files, True)
    after_safe = siq_json(siq, safe_files)
    after_full = siq_json(siq, full_files)

    stats = collections.defaultdict(lambda: collections.Counter())
    examples = collections.defaultdict(list)
    for f in failing:
        name = os.path.basename(f)
        diags = before[name]
        first = diags[0]
        code = first["code"]
        s = stats[code]
        s["programs"] += 1
        s["errors_before"] += len(diags)
        if first.get("fix"):
            s["first_has_fix"] += 1
        if any(d.get("fix") for d in diags):
            s["some_fix"] += 1
        rest_safe = after_safe.get(name, [])
        rest_full = after_full.get(name, [])
        if not rest_safe:
            s["compiles_after_fix"] += 1
        elif len(rest_safe) < len(diags):
            s["fewer_errors_after_fix"] += 1
        else:
            s["no_better_after_fix"] += 1
            if len(examples[code]) < 3:
                examples[code].append(name)
        if not rest_full:
            s["compiles_after_fix_all"] += 1
        if code not in [d["code"] for d in rest_safe]:
            s["code_gone_after_fix"] += 1
    total = len(failing)
    rows = []
    for code, s in stats.items():
        n = s["programs"]
        rows.append({
            "code": code, "programs": n,
            "first_has_fix": s["first_has_fix"],
            "compiles_after_fix": s["compiles_after_fix"],
            "compiles_after_fix_all": s["compiles_after_fix_all"],
            "code_gone_after_fix": s["code_gone_after_fix"],
            "fewer_errors_after_fix": s["fewer_errors_after_fix"],
            "no_better_after_fix": s["no_better_after_fix"],
            "examples_no_better": examples[code],
        })
    rows.sort(key=lambda r: (r["compiles_after_fix"] / r["programs"], -r["programs"], r["code"]))
    summary = {
        "seed": args.seed, "candidates": len(candidates), "failing": total,
        "compile_after_fix": sum(r["compiles_after_fix"] for r in rows),
        "compile_after_fix_all": sum(r["compiles_after_fix_all"] for r in rows),
        "codes": rows,
    }
    print(f"{len(candidates)} programs, {total} fail to compile; one `siq fix` leaves {summary['compile_after_fix']} compiling, `fix --all` {summary['compile_after_fix_all']}\n")
    print(f"{'code':<8}{'n':>5}{'has fix':>9}{'fix ok':>8}{'all ok':>8}{'gone':>7}{'fewer':>7}{'same':>6}  no better, for example")
    for r in rows:
        print(f"{r['code']:<8}{r['programs']:>5}{r['first_has_fix']:>9}{r['compiles_after_fix']:>8}{r['compiles_after_fix_all']:>8}{r['code_gone_after_fix']:>7}{r['fewer_errors_after_fix']:>7}{r['no_better_after_fix']:>6}  {' '.join(r['examples_no_better'])}")
    if args.holes:
        report_holes(siq, work, failing, before, args.programs)
    if args.json:
        with open(args.json, "w", encoding="utf8") as f:
            json.dump(summary, f, indent=1)
    if not args.keep:
        shutil.rmtree(work, ignore_errors=True)


if __name__ == "__main__":
    main()
