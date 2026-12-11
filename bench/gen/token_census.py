"""Offline token census with public tokenizers (9.198). No model, no network, deterministic.

    python token_census.py [--out FILE] [--json FILE] [--proxy]

Counts with `tiktoken` `cl100k_base` and `o200k_base` when the package and both vocabularies are available locally
(no download is attempted when the cache is complete; point TIKTOKEN_CACHE_DIR at it if it is not in the default
place). Without them, or with --proxy, the counts come from a PROXY that is not a tokenizer: UTF-8 bytes divided by
four, and a word-and-symbol count (`\\w+` runs and single other characters). The proxy orders programs, it does not
price them, and every table says which counter produced it. Closed models' tokenizers are not available, so none of
these numbers prices a model run.

Sections: (A) spec layers and the share of a first message, (B) tokens per task and per language on the paired sets
(the 12 tasks that have all five languages, the 25 with Python, the 100 Siqod references, the 30 large tasks), with
the difference between the two tokenizers, (C) keywords and effect marks: how often each is one token in real files,
(D) identifier length: share of one- and two-letter identifiers and the mean length, keywords left out, per language.
A census, not a rule: no change of syntax or names follows from it without first-try data (9.120).
"""
import glob
import json
import os
import re
import statistics
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.normpath(os.path.join(HERE, "..", ".."))
ENCODINGS = ("cl100k_base", "o200k_base")


def read(path):
    with open(path, encoding="utf-8", errors="replace", newline="") as f:
        return f.read().replace("\r\n", "\n")


class Counter:
    """tiktoken encodings by name, or the proxy; `name` says which one is in use."""

    def __init__(self, force_proxy=False):
        self.encs = {}
        self.proxy = True
        self.reason = "forced by --proxy" if force_proxy else ""
        if not force_proxy:
            try:
                import tiktoken
                self.encs = {n: tiktoken.get_encoding(n) for n in ENCODINGS}
                self.proxy = False
            except Exception as e:  # not installed, or a vocabulary is not cached
                self.reason = f"tiktoken unavailable ({type(e).__name__})"
        self.names = list(ENCODINGS) if not self.proxy else ["proxy-bytes/4", "proxy-words"]

    def count(self, text):
        """tuple of counts, one per name in self.names."""
        if self.proxy:
            return (-(-len(text.encode("utf-8")) // 4), len(re.findall(r"\w+|[^\w\s]", text)))
        return tuple(len(self.encs[n].encode(text)) for n in ENCODINGS)

    def pieces(self, text, which=0):
        """[(start_char, end_char)] of every token (tiktoken only)."""
        enc = self.encs[ENCODINGS[which]]
        ids = enc.encode(text)
        _, offs = enc.decode_with_offsets(ids)
        offs = list(offs) + [len(text)]
        return [(offs[i], offs[i + 1]) for i in range(len(ids))]


def tid(path):
    return os.path.basename(path).split(".")[0].split("-")[0]


def sets():
    """The paired sets: name -> {language: {key: [paths]}}."""
    g = lambda pat: {tid(p): [p] for p in sorted(glob.glob(os.path.join(ROOT, pat)))}
    py, sq = g("bench/gen/reference/python/*.py"), g("bench/gen/reference/siqod/*.sq")
    go, rs, ts = g("bench/gen/eval61/reference/go/*.go"), g("bench/gen/eval61/reference/rust/*.rs"), g("bench/gen/eval61/reference/ts/*.ts")
    c12 = sorted(set(go) & set(rs) & set(ts) & set(py) & set(sq))
    c25 = sorted(set(py) & set(sq))
    large_sq, large_py = {}, {}
    for d in sorted(glob.glob(os.path.join(ROOT, "bench/gen/eval61_large/*/"))):
        t = os.path.basename(d.rstrip("/\\"))
        large_sq[t] = sorted(glob.glob(os.path.join(d, "ref/siqod/**/*.sq"), recursive=True))
        large_py[t] = sorted(glob.glob(os.path.join(d, "ref/python/**/*.py"), recursive=True))
    large = sorted(t for t in large_sq if large_sq[t])
    c12b = sorted(set(go) & set(rs) & set(ts) & set(sq))
    return {
        "12 tasks with Rust, Go and TypeScript (Siqod, no Python for most)": ({"siqod": sq, "rust": rs, "go": go, "ts": ts}, c12b),
        "6 of those 12 that also have Python (all five languages)": ({"siqod": sq, "python": py, "rust": rs, "go": go, "ts": ts}, c12),
        "25 tasks, Siqod and Python": ({"siqod": sq, "python": py}, c25),
        "100 tasks, Siqod only": ({"siqod": sq}, sorted(sq)),
        "30 large tasks, Siqod and Python": ({"siqod": large_sq, "python": large_py}, large),
    }


KW = {
    "siqod": set("fn let var if else match for while loop return pub use struct enum trait impl in test prop bench break continue assert requires ensures extern const type true false as mut self where not and or unsafe".split()),
    "python": set("def class if elif else for while return import from in not and or is None True False break continue lambda with try except finally pass yield as del global nonlocal assert raise async await".split()),
    "rust": set("fn let mut if else match for while loop return pub use struct enum trait impl in break continue const type true false as self Self where mod crate super move ref static unsafe dyn async await".split()),
    "go": set("func var const type struct interface package import if else for range return switch case default break continue go defer chan map nil true false select fallthrough goto".split()),
    "ts": set("function const let var if else for while do return import export from class interface type enum extends implements new this true false null undefined typeof instanceof in of async await try catch finally throw switch case default break continue as readonly public private static".split()),
}
EXT = {".sq": "siqod", ".py": "python", ".rs": "rust", ".go": "go", ".ts": "ts"}


def strip_noise(src, lang):
    """Source without comments and with string contents emptied (so identifiers are only code)."""
    if lang == "python":
        src = re.sub(r'"""[\s\S]*?"""', '""', src)
        src = re.sub(r"#[^\n]*", "", src)
    else:
        src = re.sub(r"/\*[\s\S]*?\*/", "", src)
        src = re.sub(r"//[^\n]*", "", src)
    src = re.sub(r'"(?:[^"\\\n]|\\.)*"', '""', src)
    src = re.sub(r"'(?:[^'\\\n]|\\.)*'", "''", src)
    return src


def identifiers(src, lang):
    out = []
    for m in re.finditer(r"(?<![\w.])[A-Za-z_][A-Za-z0-9_]*|(?<=\.)[A-Za-z_][A-Za-z0-9_]*", strip_noise(src, lang)):
        w = m.group()
        if w not in KW[lang]:
            out.append(w)
    return out


def table(rows, head):
    w = [max(len(str(r[i])) for r in rows + [head]) for i in range(len(head))]
    fmt = lambda r: "  ".join(str(c).rjust(w[i]) if i else str(c).ljust(w[i]) for i, c in enumerate(r))
    return "\n".join([fmt(head), fmt(["-" * x for x in w])] + [fmt(r) for r in rows])


def lang_texts(spec, c, keys, lang):
    return [read(p) for k in keys for p in spec[lang].get(k, [])]


def main():
    args = sys.argv[1:]
    C = Counter("--proxy" in args)
    out = []
    P = out.append
    P(f"Token census, counter: {', '.join(C.names)}" + (f"  [PROXY, not a tokenizer: {C.reason}]" if C.proxy else ""))
    P("Closed models' tokenizers are not available: these numbers order programs, they do not price a run.\n")
    result = {"counter": C.names, "proxy": C.proxy}

    # (A) spec layers
    P("(A) Specification layers (tokens)")
    layers = [("spec/core.md", "core"), ("spec/siqod.llms.md", "full reference")]
    rows, topics = [], []
    for rel, label in layers:
        t = read(os.path.join(ROOT, rel))
        rows.append([label, len(t)] + list(C.count(t)))
    for p in sorted(glob.glob(os.path.join(ROOT, "spec/topics/*.md"))):
        t = read(p)
        topics.append((os.path.basename(p)[:-3], len(t), C.count(t)))
    big = max(topics, key=lambda x: x[2][0])
    rows.append([f"{len(topics)} topic sheets: total", sum(x[1] for x in topics)] + [sum(x[2][i] for x in topics) for i in range(len(C.names))])
    rows.append([f"largest sheet ({big[0]})", big[1]] + list(big[2]))
    P(table(rows, ["layer", "chars"] + C.names))
    result["layers"] = rows
    prompt = read(os.path.join(HERE, "eval61", "prompt_siqod.md"))
    task_dirs = sorted(glob.glob(os.path.join(HERE, "eval61", "tasks", "*", "task.md")))
    task_t = sorted(C.count(read(p))[0] for p in task_dirs)
    large_t = sorted(C.count(read(p))[0] for p in glob.glob(os.path.join(HERE, "eval61_large", "*", "task.md")))
    pt = C.count(prompt)[0]
    P(f"\nA first message of the 6.1 runs = prompt template ({pt} tokens, first counter) + spec layer + task text")
    P(f"  task text, median over {len(task_t)} small tasks: {int(statistics.median(task_t))} tokens; over {len(large_t)} large tasks: {int(statistics.median(large_t))}")
    core_t, full_t = rows[0][2], rows[1][2]
    for label, tt in (("small task", int(statistics.median(task_t))), ("large task", int(statistics.median(large_t)))):
        for sname, sv in (("core", core_t), ("full reference", full_t)):
            tot = pt + sv + tt
            P(f"  {label}, {sname}: first message {tot} tokens, spec share {100 * sv / tot:.0f}% (first counter: {C.names[0]})")
    P("")

    S = sets()
    # (B) tokens per task and language
    P("(B) Reference programs, tokens per set and language (sum over the set's files; all files of a task for the large ones)")
    result["sets"] = {}
    per_task_rows = []
    for name, (spec, keys) in S.items():
        rows = []
        base = {}
        for lang in spec:
            texts = lang_texts(spec, None, keys, lang)
            nfiles = len(texts)
            cs = [C.count(t) for t in texts]
            tot = [sum(c[i] for c in cs) for i in range(len(C.names))]
            base[lang] = tot
            rows.append([lang, nfiles] + tot + [f"{tot[1] / tot[0]:.3f}"] + [f"{tot[0] / len(keys):.1f}"])
        for r in rows:
            r.append(f"{base[r[0]][0] / base['siqod'][0]:.2f}" if "siqod" in base else "")
        P(f"{name} ({len(keys)} tasks)")
        P(table(rows, ["language", "files"] + C.names + [f"{C.names[1]}/{C.names[0]}", "per task", "vs siqod"]))
        P("")
        result["sets"][name] = rows
        if name.startswith(("6 of", "25", "30")):
            for k in keys:
                row = [name.split(" ")[0] + "-" + name.split(" ")[-1] if False else name[:12], k]
                for lang in spec:
                    tt = sum(C.count(read(p))[0] for p in spec[lang].get(k, []))
                    row.append(tt)
                per_task_rows.append((name, k, list(spec), row[2:]))
    # (C) keywords and effect marks in real Siqod files
    P("(C) Siqod keywords and effect marks in the 100 references and the 30 large tasks' Siqod files: occurrences, and how often the word is ONE token by itself")
    if C.proxy:
        P("  (needs a real tokenizer: skipped with the proxy)\n")
    else:
        files = [p for ps in S["100 tasks, Siqod only"][0]["siqod"].values() for p in ps]
        files += [p for ps in S["30 large tasks, Siqod and Python"][0]["siqod"].values() for p in ps]
        texts = [strip_noise(read(p), "siqod") for p in files]
        marks = [m for m in sorted(set(re.findall(r"!([a-z_]+)", "\n".join(texts)))) if m]
        pats = [(w, re.compile(r"(?<![\w.])" + re.escape(w) + r"(?![\w])")) for w in sorted(KW["siqod"])]
        pats += [("!" + m, re.compile(r"!" + re.escape(m) + r"(?![\w])")) for m in marks]
        rows = []
        for w, pat in pats:
            res = {i: [0, 0, 0] for i in range(2)}
            for t in texts:
                spans = [m.span() for m in pat.finditer(t)]
                if not spans:
                    continue
                for which in range(2):
                    pcs = C.pieces(t, which)
                    starts = [a for a, _ in pcs]
                    import bisect
                    for a, b in spans:
                        i = bisect.bisect_right(starts, a) - 1
                        # tokens that overlap [a, b)
                        j = i
                        n = 0
                        while j < len(pcs) and pcs[j][0] < b:
                            n += 1
                            j += 1
                        # one token by itself: exactly the word, with at most a leading space or newline
                        exact = n == 1 and t[pcs[i][0]:pcs[i][1]].strip() == t[a:b]
                        res[which][0] += 1
                        res[which][1] += 1 if exact else 0
                        res[which][2] += n
            if res[0][0]:
                rows.append([w, res[0][0], f"{100 * res[0][1] / res[0][0]:.0f}%", f"{100 * res[1][1] / res[1][0]:.0f}%", f"{res[0][2] / res[0][0]:.2f}"])
        rows.sort(key=lambda r: -r[1])
        P(table(rows, ["word", "uses", f"one token ({C.names[0]})", f"one token ({C.names[1]})", f"tokens touched ({C.names[0]})"]))
        notone = [r[0] for r in rows if r[2] != "100%" or r[3] != "100%"]
        P(f"\n  words that are not always one token by themselves: {', '.join(notone) if notone else 'none'}\n")
        result["keywords"] = rows

    # (D) identifiers
    P("(D) Identifiers (keywords, comments and string contents left out; every occurrence counts): share of one- and two-letter names, mean length")
    rows = []
    for name, (spec, keys) in S.items():
        for lang in spec:
            ids = [w for t in lang_texts(spec, None, keys, lang) for w in identifiers(t, lang)]
            if not ids:
                continue
            L = [len(w) for w in ids]
            uniq = set(ids)
            rows.append([name.split(' ')[0] + (' large' if 'large' in name else '') + (' (+py)' if name.startswith('6 of') else ''), lang, len(ids),
                         f"{100 * sum(1 for l in L if l == 1) / len(L):.1f}%", f"{100 * sum(1 for l in L if l <= 2) / len(L):.1f}%",
                         f"{statistics.mean(L):.2f}", len(uniq), f"{statistics.mean(len(u) for u in uniq):.2f}"])
    P(table(rows, ["set", "language", "occurrences", "1 letter", "<=2 letters", "mean len", "distinct", "mean len distinct"]))
    P("  Python's builtins and library names (len, range, print, ...) are identifiers here; Siqod's std names after a dot are too.")
    result["identifiers"] = rows

    # per-task detail
    P("\n(E) Per task, tokens of the first counter (" + C.names[0] + ")")
    for name, (spec, keys) in S.items():
        if len(spec) < 2:
            continue
        rows = []
        for k in keys:
            rows.append([k] + [sum(C.count(read(p))[0] for p in spec[l].get(k, [])) for l in spec])
        P(f"{name}")
        P(table(rows, ["task"] + list(spec)))
        P("")
    text = "\n".join(out) + "\n"
    if "--out" in args:
        with open(args[args.index("--out") + 1], "w", encoding="utf-8", newline="\n") as f:
            f.write(text)
    if "--json" in args:
        with open(args[args.index("--json") + 1], "w", encoding="utf-8", newline="\n") as f:
            json.dump(result, f, indent=1)
    sys.stdout.write(text)


if __name__ == "__main__":
    main()
