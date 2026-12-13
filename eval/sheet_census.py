"""Census of the language sheet (`spec/core.md`): which lines, methods and module names programs actually use, and what the unused ones cost in tokens.

    python -I eval/sheet_census.py [--sheet spec/core.md] [--json] DIR_OR_FILE [DIR_OR_FILE ...]

Reads every `*.sq` file under the given paths (read-only) and prints AGGREGATE counts only: no source text, no file names, no task text. The unit of use is a
FILE (a program): a name counts once per file that mentions it, so a long file does not outweigh a short one. Method names are matched by name, not by receiver type
(`len` of a list and of a text are one atom), which can only over-count use, never under-count it. Tokens are the repository's counter (`eval/common.py`, cl100k).
Several path groups can be given with `--group NAME=PATH` to get one table column per group (for example the final sources of a run against the repository's own programs).
Run it with `python -I`."""
import argparse
import json
import os
import re
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import common  # noqa: E402

REPO = os.path.dirname(HERE)

# Features of the sheet lines that are not name lists: (key, regex on the source with strings and comments blanked). A sheet line is matched by its `needle`.
FEATURES = [
    ("let", r"\blet\b"), ("var", r"\bvar\b"), ("print", r"\bprint\("), ("arg", r"\barg\("), ("args", r"\bargs\("),
    ("min", r"(?<![.\w])min\("), ("max", r"(?<![.\w])max\("), ("abs", r"(?<![.\w])abs\("), ("gcd", r"(?<![.\w])gcd\("), ("pow", r"(?<![.\w])pow\("),
    ("to[T]", r"\.to\[\w+\]\("), ("**", r"\*\*"), ("bitops", r"<<|>>|[^&]&[^&]|(?<!\|)\|(?!\|)[^|]*\s(?=\w)|\^|~"), ("interp", r"\{"),
    ("a+b join", r"\+"), ("var xs=[]", r"=\s*\[\]"), ("Map.new", r"\bMap\.new\("), ("xs[i][j]=v", r"\]\s*\[[^\]]*\]\s*="),
    ("for", r"\bfor\b"), ("while", r"\bwhile\b"), ("loop", r"\bloop\b"), ("break", r"\bbreak\b"), ("continue", r"\bcontinue\b"), ("return", r"\breturn\b"),
    ("..=", r"\.\.="), ("..", r"\.\."), ("tuple pattern", r"\(\s*\w+\s*,\s*\w+\s*\)\s*="), ("enumerate", r"\.enumerate\("),
    ("closure |x|", r"\|[\w\s,()]*\|"), ("_ closure", r"\(\s*_[^,)]*\)|\(\s*\d+\s*,\s*_"), ("sort_by", r"\.sort_by\("),
    ("mut param", r"\bmut\s+\w+\s*:"), ("mut arg", r"\(\s*mut\s+\w+|,\s*mut\s+\w+"), ("derive", r"@derive"), ("struct", r"\bstruct\b"), ("enum", r"\benum\b"),
    ("match", r"\bmatch\b"), ("guard", r"\bif\b[^{\n]*=>"), ("?", r"\?(?!\w)"), ("impl", r"\bimpl\b"), ("pub fn", r"\bpub\s+fn\b"), ("effects !", r"\)\s*->\s*[^{\n]*!\w+"),
    ("test", r"\btest\s*\""), ("else if", r"\belse\s+if\b"), ("else{if", r"\belse\s*\{\s*\n?\s*if\b"), ("and", r"\band\b"), ("or", r"\bor\b"), ("not", r"\bnot\b"),
    ("some", r"\bsome\("), ("none", r"\bnone\b"), ("ok", r"\bok\("), ("err", r"\berr\("), ("assert", r"\bassert\b"), ("unit ()", r"\(\)"),
    ("while let", r"\bwhile\s+let\b"), ("if let", r"\bif\s+let\b"), ("fn", r"\bfn\b"), ("use", r"\buse\b"), ("const", r"\bconst\b"), ("trait", r"\btrait\b"),
    ("defer", r"\bdefer\b"), ("as", r"\bas\b"), ("type", r"\btype\b"), ("Self", r"\bSelf\b"), ("mut self", r"\bmut\s+self\b"),
]
FEATURE_RX = {k: re.compile(v) for k, v in FEATURES}
# Features of the raw text (strings are not blanked): the escapes of a text, which the sheet once listed.
RAW_FEATURES = [("escape \\n", r"\\n"), ("escape \\t", r"\\t"), ("escape \\\\", r"\\\\"), ("escape \\\"", r'\\"'), ("escape \\r", r"\\r"), ("escape \\{", r"\\\{")]
RAW_RX = {k: re.compile(v) for k, v in RAW_FEATURES}

# which features belong to which prose or code line of the sheet (matched by a needle of the line)
LINE_FEATURES = [
    ("`let` binds", ["let", "var"]), ("In scope:", ["args", "arg", "print", "min", "max", "abs", "gcd", "pow"]), ("Reserved:", []), ("Types:", ["some", "none", "ok", "err", "unit ()"]),
    ("No implicit conversions", ["to[T]", "**", "bitops", "interp", "a+b join"]), ("Overflow, division", ["var xs=[]", "Map.new", "xs[i][j]="]),
    ("A block's last", ["for", "while", "loop", "break", "continue", "return", "..="]), ("Tuples:", ["tuple pattern", "enumerate"]),
    ("Closures `|x|", ["closure |x|", "_ closure", "sort_by"]), ("`mut p:T`", ["mut param", "mut arg"]), ("`match` covers", ["match", "guard", "?", "impl"]),
    ("A `pub` function", ["effects !", "pub fn"]), ("`test\"name\"", ["test", "assert"]),
]

MODULES = "fs env time math json task net http regex csv date cli log url base64 hash compress crypto tls png template".split()
TYPES = "Int Float Bool Char Str List Map Set Opt Res".split()
# prose words of the library block that are not names
NOT_NAMES = set("a b d n w y sep s xs m k v p list lists omit it methods keep the main may return an is printed status no err ok reads sign spaces whitespace drops not".split())

STR_RX = re.compile(r'"(?:\\.|[^"\\])*"')


def blank(src):
    """Remove comments; keep the `{expr}` parts of strings (code) and drop the rest of the text."""
    src = re.sub(r"//[^\n]*", "", src)

    def keep(m):
        return '"' + " ".join(re.findall(r"\{([^{}]*)\}", m.group(0))) + '"'
    return STR_RX.sub(keep, src)


def sheet_lines(path):
    """The lines of the sheet with their kind: ('prose'|'code'|'lib'), index. Fenced example code is `code`; the block after `Library` is `lib`."""
    out, fence, lib = [], False, False
    for i, line in enumerate(open(path, encoding="utf-8", newline="").read().replace("\r\n", "\n").split("\n")):
        if line.startswith("```"):
            if fence:
                fence = False
                lib = False
            else:
                fence = True
                lib = lib or False
            continue
        if not line.strip():
            continue
        if not fence and line.startswith("Library"):
            lib = True
        kind = "lib" if (fence and lib) else "code" if fence else "prose"
        if kind == "code" and re.match(r"(List|Str|Char|Int|IO|Opt/Res):", line):
            kind = "lib"
        out.append((i + 1, kind, line))
    return out


def lib_atoms(line):
    """Names in a library row: the identifiers after the first colon that are method or function names (not prose, not type words)."""
    body = line.split(":", 1)[1] if ":" in line else line
    body = re.sub(r"`[^`]*`", " ", body)
    body = re.sub(r"\([^)]*\)", lambda m: " ", body) if False else body
    names = []
    for m in re.finditer(r"(?<![\w.>\[])([A-Za-z_][A-Za-z0-9_]*(?:\.[a-z_][A-Za-z0-9_]*)?)", body):
        w = m.group(1)
        pre = body[max(0, m.start() - 2):m.start()]
        if pre.endswith("->") or w in NOT_NAMES or w in TYPES or w in ("Char", "Float", "Map", "Set", "IO", "List", "Str", "Int"):
            continue
        if w in names or w.split(".")[0] in TYPES:
            continue
        names.append(w)
    return names


def methods_of(text):
    return set(re.findall(r"\.([A-Za-z_]\w*)", text)) | set(re.findall(r"(?<![.\w])([A-Za-z_]\w*)\(", text))


def load(paths):
    files = []
    for p in paths:
        if os.path.isfile(p):
            files.append(p)
            continue
        for root, _, names in os.walk(p):
            for n in names:
                if n.endswith(".sq"):
                    files.append(os.path.join(root, n))
    return sorted(files)


def census(files, sheet):
    lines = sheet_lines(sheet)
    docs = []
    for f in files:
        try:
            raw = open(f, encoding="utf-8", errors="replace", newline="").read().replace("\r\n", "\n")
        except OSError:
            continue
        t = blank(raw)
        feats = {k for k, rx in FEATURE_RX.items() if rx.search(t)} | {k for k, rx in RAW_RX.items() if rx.search(raw)}
        docs.append((methods_of(t), feats, {m for m in MODULES if re.search(r"(?<![.\w])" + m + r"\.", t)}, t))
    n = len(docs)
    res = {"files": n, "atoms": {}, "features": {}, "modules": {}}
    for _, feats, mods, _t in docs:
        for k in feats:
            res["features"][k] = res["features"].get(k, 0) + 1
        for m in mods:
            res["modules"][m] = res["modules"].get(m, 0) + 1
    names = set()
    for _, kind, line in lines:
        if kind == "lib":
            names.update(lib_atoms(line))
    for a in names:
        if "." in a:
            rx = re.compile(r"(?<![.\w])" + re.escape(a) + r"\b")
            res["atoms"][a] = sum(1 for _ms, _f, _m, t in docs if rx.search(t))
        else:
            res["atoms"][a] = sum(1 for ms, _f, _m, _t in docs if a in ms)
    return res, lines


def token_cost(name):
    return common.count_tokens(" " + name)


def report(groups, sheet, as_json=False):
    cens = {}
    lines = None
    for g, files in groups:
        cens[g], lines = census(files, sheet)
    sheet_tokens = common.count_tokens(open(sheet, encoding="utf-8", newline="").read().replace("\r\n", "\n"))
    out = {"sheet": os.path.basename(sheet), "sheet_tokens": sheet_tokens, "groups": {g: c["files"] for g, c in cens.items()}, "lines": [], "unused_atoms": [], "unused_modules": []}
    g0 = list(cens)
    for no, kind, line in lines:
        row = {"line": no, "kind": kind, "tokens": common.count_tokens(line + "\n")}
        if kind == "lib":
            at = lib_atoms(line)
            row["atoms"] = len(at)
            for g in g0:
                row["used_" + g] = sum(1 for a in at if cens[g]["atoms"].get(a, 0) > 0)
            row["unused_all"] = [a for a in at if all(cens[g]["atoms"].get(a, 0) == 0 for g in g0)]
            row["unused_tokens"] = sum(token_cost(a) for a in row["unused_all"])
        for needle, feats in LINE_FEATURES:
            if needle in line and kind != "lib":
                row["features"] = {g: {f: cens[g]["features"].get(f, 0) for f in feats} for g in g0}
                if needle == "In scope:":
                    row["modules"] = {g: {m: cens[g]["modules"].get(m, 0) for m in MODULES} for g in g0}
        out["lines"].append(row)
    atoms = {a for c in cens.values() for a in c["atoms"]}
    for a in sorted(atoms):
        use = {g: cens[g]["atoms"].get(a, 0) for g in g0}
        if all(v == 0 for v in use.values()):
            out["unused_atoms"].append({"name": a, "tokens": token_cost(a)})
    for m in MODULES:
        use = {g: cens[g]["modules"].get(m, 0) for g in g0}
        if all(v == 0 for v in use.values()):
            out["unused_modules"].append({"name": m, "tokens": token_cost(m)})
    out["modules"] = {g: cens[g]["modules"] for g in g0}
    out["features"] = {g: cens[g]["features"] for g in g0}
    out["atom_use"] = {g: dict(sorted(cens[g]["atoms"].items(), key=lambda kv: -kv[1])) for g in g0}
    return out


def print_report(out):
    print(f"sheet {out['sheet']}: {out['sheet_tokens']} tokens; groups {out['groups']}")
    print("\nlines by tokens (line number, kind, tokens, for a library row: names used / names, tokens of unused names):")
    for r in sorted(out["lines"], key=lambda r: -r["tokens"]):
        extra = ""
        if r["kind"] == "lib":
            extra = f"  names {r['atoms']}, unused in all groups {len(r['unused_all'])} ({r['unused_tokens']} tokens)" + "".join(f"  used[{k[5:]}]={v}" for k, v in r.items() if k.startswith("used_"))
        if "features" in r:
            extra = "".join(f"  [{g}] " + " ".join(f"{k}={v}" for k, v in fe.items()) for g, fe in r["features"].items())
        print(f"  {r['line']:3d} {r['kind']:5s} {r['tokens']:4d}{extra}")
    print(f"\nlibrary names used by no program of any group: {len(out['unused_atoms'])}, {sum(a['tokens'] for a in out['unused_atoms'])} tokens")
    print("  " + " ".join(f"{a['name']}" for a in sorted(out["unused_atoms"], key=lambda a: -a["tokens"])))
    print(f"modules used by no program: {[m['name'] for m in out['unused_modules']]}")
    for g, mods in out["modules"].items():
        print(f"\nmodules used [{g}] (files): " + ", ".join(f"{k} {v}" for k, v in sorted(mods.items(), key=lambda kv: -kv[1])))
    for g, fe in out["features"].items():
        print(f"\nfeatures used [{g}] (files): " + ", ".join(f"{k} {v}" for k, v in sorted(fe.items(), key=lambda kv: -kv[1])))
    for g, at in out["atom_use"].items():
        print(f"\nlibrary names [{g}] (files that use each): " + ", ".join(f"{k} {v}" for k, v in at.items()))


def selftest():
    import tempfile
    d = tempfile.mkdtemp(prefix="census-", dir=os.environ.get("EVAL_SCRATCH") or None)
    try:
        p = os.path.join(d, "a.sq")
        with open(p, "w", newline="\n") as f:
            f.write('fn main(){\nlet xs=[3,1,2]\nlet s="a"+"{xs.len()}"\nfs.exists("x")\nprint(xs.sorted().join(","))\n// xs.unique()\nif true{1}else if false{2}else{3}\n}\n')
        sheet = os.path.join(d, "core.md")
        with open(sheet, "w", newline="\n") as f:
            f.write("# t\n\n```\nList: len sorted unique join(sep) nothere\n```\n")
        out = report([("t", load([d]))], sheet)
        used = out["atom_use"]["t"]
        assert used["len"] == 1 and used["sorted"] == 1 and used["join"] == 1, used
        assert used["unique"] == 0 and used["nothere"] == 0, used
        assert out["modules"]["t"].get("fs") == 1 and "math" in [m["name"] for m in out["unused_modules"]]
        assert out["features"]["t"].get("else if") == 1
        assert "a.sq" not in json.dumps(out)
    finally:
        import shutil
        shutil.rmtree(d, ignore_errors=True)
    print("sheet_census selftest passed")


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("paths", nargs="*")
    ap.add_argument("--group", action="append", default=[], help="NAME=PATH[;PATH]: a named group of programs")
    ap.add_argument("--sheet", default=os.path.join(REPO, "spec", "core.md"))
    ap.add_argument("--json", action="store_true")
    ap.add_argument("--selftest", action="store_true")
    a = ap.parse_args()
    if a.selftest:
        return selftest()
    groups = []
    for g in a.group:
        name, _, ps = g.partition("=")
        groups.append((name, load(ps.split(";"))))
    if a.paths:
        groups.append(("all", load(a.paths)))
    if not groups:
        raise SystemExit("no programs given")
    out = report(groups, a.sheet)
    if a.json:
        print(json.dumps(out, indent=1))
    else:
        print_report(out)


if __name__ == "__main__":
    main()
