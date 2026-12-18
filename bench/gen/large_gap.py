"""Why the 30 large programs are longer in Siqod than in Python, by construct class and by task (9.199). No model.

    python large_gap.py [--out FILE]

Every token of every hand-written reference of the 30 large tasks (`bench/gen/eval61_large/*/ref/{siqod,python}`) is
counted with tiktoken `cl100k_base` and attributed to a construct class: a token's one unit is shared out over its
characters (a space belongs to the word after it, a line break and the indentation after it to `layout`), each character has
the class of the construct it is in, so the classes of a file add up to the file's token count exactly (checked) and the
class differences add up to the difference of the two languages (checked). A token that spans two constructs (`}else{`,
`)?`) is split between them: a count by class is an attribution, not a price of removing the class.

The classes are the same for both languages; a class with 0 in one language is a construct that language does not have.
Also printed: style counters for both sets of references (comments, type hints, docstrings, longhand idioms) and the
result of mechanical, SIMULATED rewrites (a re-tokenised text, never compiled or run) for the proposals of 9.199.
"""
import bisect
import collections
import glob
import os
import re
import sys

import tiktoken

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
from token_census import read, ROOT, table  # noqa: E402

ENC = tiktoken.get_encoding("cl100k_base")
CLASSES = [
    "imports (use / import)",
    "signature: names and parameters",
    "signature: parameter and field types",
    "signature: Res/Opt in types",
    "signature: effect marks",
    "declarations (struct, enum, impl, class)",
    "pub",
    "braces / block colons",
    "layout (line breaks, indentation)",
    "binding keywords (let, var)",
    "control keywords",
    "error handling (? ok err raise try ...)",
    "calls: local functions and methods",
    "calls: library, builtin and std names",
    "constructors and type names in bodies",
    "variables, fields, other names",
    "string literals",
    "numbers",
    "punctuation and operators",
    "comments and docstrings",
]
CI = {c: i for i, c in enumerate(CLASSES)}
CTRL = {
    "siqod": set("if else match for while loop return break continue in and or not as where".split()),
    "python": set("if elif else for while return break continue in and or not is as with lambda yield pass del global nonlocal assert".split()),
}
ERRW = {
    "siqod": set("Res Opt ok err some none unwrap unwrap_or unwrap_or_else ok_or map_err expect is_ok is_err is_some is_none or_else".split()),
    "python": set("raise try except finally Exception ValueError KeyError IndexError RuntimeError OSError TypeError Optional".split()),
}
STRUCTW = {"siqod": ("struct", "enum", "impl", "trait", "type", "test", "extern", "const"),
           "python": ("class", "@dataclass", "@")}


def mask_spans(src, lang):
    """list of (start, end, class) for comments, strings and numbers."""
    spans = []
    taken = [False] * (len(src) + 1)

    def add(m, cls):
        a, b = m.span()
        if not any(taken[a:b]):
            for i in range(a, b):
                taken[i] = True
            spans.append((a, b, cls))
    if lang == "python":
        for m in re.finditer(r'(?s)(?:[rbfRBF]{0,2})(?:"""[\s\S]*?"""|\'\'\'[\s\S]*?\'\'\')', src):
            add(m, "comments and docstrings")
        for m in re.finditer(r"#[^\n]*", src):
            add(m, "comments and docstrings")
    else:
        for m in re.finditer(r"/\*[\s\S]*?\*/", src):
            add(m, "comments and docstrings")
        for m in re.finditer(r"//[^\n]*", src):
            add(m, "comments and docstrings")
    for m in re.finditer(r'[rbfRBF]{0,2}"(?:[^"\\\n]|\\.)*"' + (r"|[rbfRBF]{0,2}'(?:[^'\\\n]|\\.)*'" if lang == "python" else r"|'(?:[^'\\\n]|\\.)+'"), src):
        add(m, "string literals")
    for m in re.finditer(r"(?<![\w])\d[\w.]*", src):
        add(m, "numbers")
    return spans


def classify_chars(src, lang):
    """class index per character of src."""
    n = len(src)
    cls = [CI["variables, fields, other names"]] * n
    cls = list(cls)
    # defined local names (functions)
    if lang == "siqod":
        localdefs = set(re.findall(r"\bfn\s+([A-Za-z_]\w*)", src))
    else:
        localdefs = set(re.findall(r"\bdef\s+([A-Za-z_]\w*)", src))
    fixed = {}
    for a, b, c in mask_spans(src, lang):
        for i in range(a, b):
            fixed[i] = CI[c]
    # line by line
    pos = 0
    in_struct = False
    for line in src.split("\n"):
        start, end = pos, pos + len(line)
        pos = end + 1
        stripped = line.strip()
        lead = len(line) - len(line.lstrip())
        # layout: the newline and the indentation of this line
        for i in range(start, min(start + lead, n)):
            cls[i] = CI["layout (line breaks, indentation)"]
        if end < n:
            cls[end] = CI["layout (line breaks, indentation)"]
        code = stripped
        if not code or code.startswith(("#", "//")):
            continue
        is_import = re.match(r"(pub\s+)?use\s" if lang == "siqod" else r"(import|from)\s", code)
        is_sig = re.match(r"(pub\s+)?(extern\s+)?fn\s" if lang == "siqod" else r"(async\s+)?def\s", code)
        is_decl = code.startswith(STRUCTW[lang]) and not is_sig
        if lang == "siqod" and code.startswith(("pub struct", "pub enum", "pub trait", "pub type", "pub const")):
            is_decl = True
        if is_import:
            for i in range(start + lead, end):
                cls[i] = CI["imports (use / import)"]
            continue
        if is_decl:
            # `pub` handled below; the whole header line is a declaration
            for i in range(start + lead, end):
                cls[i] = CI["declarations (struct, enum, impl, class)"]
            in_struct = code.rstrip().endswith("{") or lang == "python"
        elif is_sig:
            sig_line(src, start + lead, end, lang, cls)
        else:
            body_line(src, start + lead, end, lang, cls, localdefs)
    for i, c in fixed.items():
        cls[i] = c
    # `pub` anywhere
    for m in re.finditer(r"(?<![\w])pub(?![\w])", src) if lang == "siqod" else []:
        for i in range(*m.span()):
            if i not in fixed:
                cls[i] = CI["pub"]
    return cls


def sig_line(src, a, b, lang, cls):
    line = src[a:b]
    depth = 0
    mode = "name"
    i = 0
    res_depth = None
    while i < len(line):
        ch = line[i]
        g = a + i
        c = "signature: names and parameters"
        if ch == "!" and lang == "siqod" and not line.startswith("!=", i):
            m = re.match(r"![a-z_]+", line[i:])
            if m:
                for k in range(m.end()):
                    cls[g + k] = CI["signature: effect marks"]
                i += m.end()
                continue
        if mode == "name" and ch == "(":
            depth = 1
        elif ch == "(" and depth:
            depth += 1
        elif ch == ")" and depth:
            depth -= 1
            if depth == 0:
                mode = "after"
        if depth == 1 and ch == ":" and mode == "name":
            mode = "ptype"
            cls[g] = CI[c]
            i += 1
            continue
        if mode == "ptype" and depth == 1 and ch == ",":
            mode = "name"
        if mode == "ptype" and ch == ")" and depth == 0:
            mode = "after"
        if line.startswith("->", i):
            mode = "rtype"
            cls[g] = cls[g + 1] = CI[c]
            i += 2
            continue
        if mode == "rtype" and ch in "{:" and not line.startswith("::", i) and depth == 0 and res_depth is None:
            mode = "after"
        if mode in ("ptype", "rtype"):
            m = re.match(r"(Res|Opt)\b", line[i:])
            if m and res_depth is None:
                res_depth = 0
            if res_depth is not None:
                if ch == "[":
                    res_depth += 1
                elif ch == "]":
                    res_depth -= 1
                c = "signature: Res/Opt in types"
                if res_depth == 0 and ch == "]":
                    res_depth = None
                    cls[g] = CI[c]
                    i += 1
                    continue
                if res_depth == 0 and ch not in "[":
                    pass
            else:
                c = "signature: parameter and field types"
        if ch in " \t":
            c = None
        if c is not None and not (mode == "after" and ch in "{"):
            cls[g] = CI[c]
        elif ch == "{":
            cls[g] = CI["braces / block colons"]
        i += 1
    # a trailing `:` of a python def and a trailing `{` of a siqod fn are block delimiters
    j = b - 1
    while j >= a and src[j] in " \t":
        j -= 1
    if j >= a and src[j] in "{:" and (lang == "siqod" or src[j] == ":"):
        cls[j] = CI["braces / block colons"]


def body_line(src, a, b, lang, cls, localdefs):
    line = src[a:b]
    # struct field line `name:Type` / `name: Type`
    field = re.match(r"(pub\s+)?[a-z_]\w*\s*:\s*[^=]+,?$", line) if lang == "siqod" else re.match(r"[a-z_]\w*\s*:\s*[A-Za-z\[][^=]*$", line)
    for m in re.finditer(r"[A-Za-z_]\w*|[^\sA-Za-z_0-9]", line):
        w = m.group()
        g = a + m.start()
        c = None
        if w[0].isalpha() or w[0] == "_":
            nxt = line[m.end():m.end() + 1]
            prev = line[m.start() - 1:m.start()] if m.start() else ""
            if w in ("let", "var") and lang == "siqod":
                c = "binding keywords (let, var)"
            elif w in ERRW[lang]:
                c = "error handling (? ok err raise try ...)"
            elif w in CTRL[lang]:
                c = "control keywords"
            elif nxt == "(" and (w in localdefs):
                c = "calls: local functions and methods"
            elif nxt == "(" and not w[0].isupper():
                c = "calls: library, builtin and std names"
            elif w[0].isupper():
                c = "constructors and type names in bodies"
            else:
                c = "variables, fields, other names"
        else:
            if w in "{}" and lang == "siqod":
                c = "braces / block colons"
            elif w == "?" and lang == "siqod":
                c = "error handling (? ok err raise try ...)"
            elif w == ":" and lang == "python" and line.rstrip().endswith(":") and m.start() == len(line.rstrip()) - 1:
                c = "braces / block colons"
            else:
                c = "punctuation and operators"
        cls[g:g + len(w)] = [CI[c]] * len(w)
    if field and lang == "siqod":
        # a struct field's type: after the first `:`
        k = line.find(":")
        for i in range(a + k + 1, b):
            if src[i] not in " \t":
                cls[i] = CI["signature: parameter and field types"]
    if lang == "siqod":
        # `=>` of a match arm and `}` closers stay braces/punctuation; closers on their own line:
        pass


def attribute(src, lang):
    """dict class -> tokens (float), file tokens (int)."""
    cls = classify_chars(src, lang)
    ids = ENC.encode(src)
    _, offs = ENC.decode_with_offsets(ids)
    offs = list(offs) + [len(src)]
    out = collections.Counter()
    layout = CI["layout (line breaks, indentation)"]
    for i in range(len(ids)):
        a, b = offs[i], offs[i + 1]
        seg = src[a:b]
        chars = []
        for k in range(a, b):
            ch = src[k]
            if ch in " \t":
                # a space belongs to the next non-space character of the token (else to the previous one)
                j = k
                while j < b and src[j] in " \t":
                    j += 1
                chars.append(cls[j] if j < b and src[j] != "\n" else cls[k - 1] if k > a else layout)
            else:
                chars.append(cls[k])
        w = 1.0 / max(1, len(chars))
        for c in chars:
            out[CLASSES[c]] += w
    return out, len(ids)


def task_files(task, lang):
    ext = "siqod" if lang == "siqod" else "python"
    pat = os.path.join(ROOT, "bench/gen/eval61_large", task, "ref", ext, "**", "*.sq" if lang == "siqod" else "*.py")
    return sorted(glob.glob(pat, recursive=True))


def rewrite_default_error(src):
    """Res[T,Str] -> Res[T] (balanced brackets, the last top-level element is exactly `Str`)."""
    out, i, n = [], 0, 0
    while i < len(src):
        j = src.find("Res[", i)
        if j < 0:
            break
        k, depth = j + 4, 1
        last = k
        while k < len(src) and depth:
            ch = src[k]
            if ch in "[(":
                depth += 1
            elif ch in "])":
                depth -= 1
            elif ch == "," and depth == 1:
                last = k + 1
            k += 1
        if src[last:k - 1] == "Str" and last > j + 4:
            out.append(src[i:last - 1] + "]")
            n += 1
        else:
            out.append(src[i:k])
        i = k
    out.append(src[i:])
    return "".join(out), n


def rewrite_unit_tail(src):
    """Drop a line `ok(())` that is the last statement of a fn body (brace depth from the text; strings blanked)."""
    lines = src.split("\n")
    stack, drop = [], set()
    for idx, line in enumerate(lines):
        code = re.sub(r'"(?:[^"\\\n]|\\.)*"', '""', line)
        code = re.sub(r"'(?:[^'\\\n]|\\.)+'", "''", code)
        t = code.strip()
        if t == "ok(())" and idx + 1 < len(lines) and lines[idx + 1].strip() == "}" and stack and stack[-1] == "fn":
            drop.add(idx)
        first = True
        for ch in code:
            if ch == "{":
                stack.append("fn" if (first and re.match(r"(pub\s+)?(extern\s+)?fn\s", t)) else "blk")
                first = False
            elif ch == "}" and stack:
                stack.pop()
    return "\n".join(l for i, l in enumerate(lines) if i not in drop), len(drop)


def rewrite_fail(src):
    """a line `return err(EXPR)` -> `fail EXPR`."""
    n = 0
    out = []
    for line in src.split("\n"):
        m = re.fullmatch(r"(\s*)return err\((.*)\)", line)
        if m and m.group(2).count("(") == m.group(2).count(")"):
            out.append(m.group(1) + "fail " + m.group(2))
            n += 1
        else:
            out.append(line)
    return "\n".join(out), n


def rewrite_discard(src):
    """`let _=EXPR` -> `EXPR`."""
    return re.subn(r"(?m)^(\s*)let _ ?= ?", r"\1", src)


def rewrite_ctor(src):
    """Map.new() / Set.new() -> Map() / Set()."""
    return re.subn(r"\b(Map|Set)\.new\(\)", r"\1()", src)


def rewrite_let(src):
    """UPPER BOUND, not a proposal: no `let ` keyword on immutable bindings."""
    return re.subn(r"(?m)^(\s*)let (?=[A-Za-z_(])", r"\1", src)


def simulate(files):
    texts = [read(f) for f in files]
    base = sum(len(ENC.encode(t)) for t in texts)
    rows = []
    for name, fn in (("default error type: `Res[T,Str]` written `Res[T]`", rewrite_default_error),
                     ("a `Res[(),E]` fn that ends without a value returns `ok(())` itself", rewrite_unit_tail),
                     ("`fail EXPR` for the statement `return err(EXPR)`", rewrite_fail),
                     ("an unused result may be dropped without `let _=`", rewrite_discard),
                     ("`Map()` and `Set()` for `Map.new()` and `Set.new()`", rewrite_ctor),
                     ("upper bound only, no proposal: no `let` on immutable bindings", rewrite_let)):
        new = [fn(t) for t in texts]
        tot = sum(len(ENC.encode(t)) for t, _ in new)
        uses = sum(k for _, k in new)
        rows.append([name, uses, base - tot, f"{100 * (base - tot) / base:.2f}%"])
    return base, rows


def style(lang, files):
    t = "\n".join(read(f) for f in files)
    n = len(files)
    out = {}
    if lang == "python":
        out["files"] = n
        out["comment lines"] = len(re.findall(r"^\s*#", t, re.M))
        out["docstrings"] = len(re.findall(r'"""', t)) // 2
        out["type hints (params and returns)"] = len(re.findall(r"->\s*\S", t)) + len(re.findall(r"\(\s*\w+\s*:\s*\w", t))
        out["blank lines"] = len(re.findall(r"^\s*$", t, re.M))
        out["max indent depth (4 spaces)"] = max((len(l) - len(l.lstrip(" "))) // 4 for l in t.split("\n"))
        out["try/except blocks"] = len(re.findall(r"^\s*try:", t, re.M))
        out["raise statements"] = len(re.findall(r"\braise\b", t))
        out["f-strings"] = len(re.findall(r'\bf"', t))
        out["list/dict/set comprehensions"] = len(re.findall(r"\[[^\]\n]* for [^\]\n]* in ", t)) + len(re.findall(r"\{[^}\n]* for [^}\n]* in ", t))
    else:
        out["files"] = n
        out["comment lines"] = len(re.findall(r"^\s*//", t, re.M))
        out["blank lines"] = len(re.findall(r"^\s*$", t, re.M))
        out["`pub` items"] = len(re.findall(r"(?<![\w])pub(?![\w])", t))
        out["fn items"] = len(re.findall(r"(?<![\w])fn\s", t))
        out["`Res[` types"] = len(re.findall(r"Res\[", t))
        out["`Opt[` types"] = len(re.findall(r"Opt\[", t))
        out["`?` operators"] = len(re.findall(r"\)\?|\w\?", t))
        out["`return err(`"] = len(re.findall(r"return err\(", t))
        out["`ok(())` and `ok(` lines"] = len(re.findall(r"(?<![\w.])ok\(", t))
        out["lines that are only `}`"] = len(re.findall(r"^\s*\}\s*$", t, re.M))
        out["longhand: `.set(`"] = len(re.findall(r"\.set\(", t))
        out["longhand: `.len()==0`"] = len(re.findall(r"\.len\(\)\s*==\s*0", t))
        out["longhand: `Map.new()` / `List.new()`"] = len(re.findall(r"(?:Map|Set|List)\.new\(\)", t))
        out["longhand: `let _ =` discards"] = len(re.findall(r"let _ ?=", t))
        out["longhand: `.to_str()`"] = len(re.findall(r"\.to_str\(\)", t))
        out["closures `_` form / `|x|` form"] = f"{len(re.findall(r'\(_[ .)]|_\.', t))} / {len(re.findall(r'\|[a-z_, ]+\|', t))}"
        out["`@derive` uses"] = len(re.findall(r"@derive", t))
    return out


def main():
    args = sys.argv[1:]
    out = []
    P = out.append
    tasks = sorted(os.path.basename(d.rstrip("/\\")) for d in glob.glob(os.path.join(ROOT, "bench/gen/eval61_large/*/")) if os.path.exists(os.path.join(d, "task.md")))
    tot = {"siqod": collections.Counter(), "python": collections.Counter()}
    fcount = {"siqod": 0, "python": 0}
    pertask = {}
    for t in tasks:
        row = {}
        for lang in ("siqod", "python"):
            ctr = collections.Counter()
            n = 0
            for f in task_files(t, lang):
                c, k = attribute(read(f), lang)
                s = sum(c.values())
                assert abs(s - k) < 1e-6, (f, s, k)
                ctr.update(c)
                n += k
            row[lang] = (ctr, n)
            tot[lang].update(ctr)
            fcount[lang] += n
        pertask[t] = row
    ts, tp = fcount["siqod"], fcount["python"]
    delta = ts - tp
    P(f"Large set: {len(tasks)} tasks, tiktoken cl100k_base. Siqod {ts} tokens, Python {tp}, difference {delta:+d} ({100 * delta / tp:+.1f}%).")
    assert abs(sum(tot['siqod'].values()) - ts) < 1e-3 and abs(sum(tot['python'].values()) - tp) < 1e-3
    rows = []
    for c in CLASSES:
        a, b = tot["siqod"][c], tot["python"][c]
        rows.append([c, f"{a:.0f}", f"{b:.0f}", f"{a - b:+.0f}", f"{100 * (a - b) / delta:+.0f}%", f"{100 * a / ts:.1f}%", f"{100 * b / tp:.1f}%"])
    rows_sorted = sorted(rows, key=lambda r: -float(r[3]))
    P("\nBy construct class (tokens attributed by character; sums of the columns equal the file totals)")
    P(table(rows_sorted + [["TOTAL", ts, tp, f"{delta:+d}", "+100%", "", ""]], ["class", "Siqod", "Python", "diff", "share of diff", "% Siqod", "% Python"]))
    P("\nBy task (references only; the ratio is Siqod / Python)")
    rows = []
    for t in tasks:
        a, b = pertask[t]["siqod"][1], pertask[t]["python"][1]
        d = {c: pertask[t]["siqod"][0][c] - pertask[t]["python"][0][c] for c in CLASSES}
        top = sorted(d.items(), key=lambda kv: -kv[1])[:2]
        rows.append([t, a, b, f"{a - b:+d}", f"{a / b:.2f}", "; ".join(f"{k.split(' (')[0].split(':')[0][:22]} {v:+.0f}" for k, v in top)])
    P(table(rows, ["task", "Siqod", "Python", "diff", "ratio", "two largest class differences"]))
    # by family
    fam = collections.defaultdict(lambda: [0, 0])
    for t in tasks:
        fam[t[0]][0] += pertask[t]["siqod"][1]
        fam[t[0]][1] += pertask[t]["python"][1]
    names = {"a": "multifile", "b": "server", "c": "parser", "d": "concurrent", "e": "data", "f": "repair"}
    P("\nBy family")
    P(table([[f"{k} {names[k]}", v[0], v[1], f"{v[0] - v[1]:+d}", f"{v[0] / v[1]:.2f}"] for k, v in sorted(fam.items())], ["family", "Siqod", "Python", "diff", "ratio"]))
    # style
    P("\nStyle counters of the references (are they idiomatic?)")
    for lang in ("python", "siqod"):
        files = [f for t in tasks for f in task_files(t, lang)]
        P(f"{lang}: " + "; ".join(f"{k} {v}" for k, v in style(lang, files).items()))
    sys.path.insert(0, os.path.join(HERE, "eval61"))
    import resparse
    P("\nWhat the models wrote (mean tokens of the final answer per solved run, 30 large tasks, from results/*.txt, cl100k_base) against the references")
    P(table([[r["file"][:-4], f'{c["siqod"]["answer_mean"]:.0f}', f'{c["python"]["answer_mean"]:.0f}', f'{100 * (c["siqod"]["answer_mean"] / c["python"]["answer_mean"] - 1):+.1f}%']
             for r in resparse.all_files() if r["file"] in ("2026-11-19-large-3samples-5langs-sonnet.txt", "2026-11-19-large-3samples-5langs-fileTool-sonnet.txt", "2026-11-20-large-3samples-5langs-haiku.txt")
             for c in [{k[0]: x for k, x in r["cells"].items() if k[1] == "ALL"}]]
            + [["hand-written references (54 files each)", f"{ts / 30:.0f}", f"{tp / 30:.0f}", f"{100 * (ts / tp - 1):+.1f}%"]],
            ["set", "Siqod", "Python", "Siqod vs Python"]))
    sq_files = [f for t in tasks for f in task_files(t, "siqod")]
    base, rows = simulate(sq_files)
    P(f"\nSIMULATED rewrites of the {len(sq_files)} Siqod references (the text is rewritten and re-tokenised, never compiled or run;"
      f" the syntax is not in the language, the saving is an estimate); base {base} tokens, gap to Python {delta:+d}")
    P(table(rows, ["rewrite", "sites", "tokens saved", "of Siqod total"]))
    text = "\n".join(out) + "\n"
    if "--out" in args:
        with open(args[args.index("--out") + 1], "w", encoding="utf-8", newline="\n") as f:
            f.write(text)
    sys.stdout.write(text)


if __name__ == "__main__":
    main()
