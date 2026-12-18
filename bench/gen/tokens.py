"""Token cost of solutions: a real tokenizer when `tiktoken` is installed, else a model.

    python tokens.py <solutions-dir> [<baseline-dir>] [--top N]

No tokenizer ships with the repository, so the cost is modelled on how byte-pair
vocabularies treat source code:

* a line break with its indentation is one token; the spaces between tokens
  are free (they merge into the next token);
* a word of up to four letters, or a common programming word of up to eight, is
  one token; any other word costs one token per four letters;
* identifiers are split at `_` and at case changes, each piece costed alone;
* a run of digits costs one token per three digits;
* common operator pairs (`==`, `->`, `()`, ...) are one token; any other
  punctuation character is one token.

The model is crude but monotone: fewer words, names and symbols never cost
more. Absolute numbers are estimates, comparisons between solutions are sound.
With a directory of baseline solutions, tasks present in both are compared.
"""

import collections
import os
import re
import sys

COMMON = set(
    """
    return function import export length reverse filter format string number
    result value values index count total append insert remove delete update
    sorted reduce range enumerate lambda default global assert except finally
    continue break struct trait impl match option unwrap print println input
    output buffer error errors parse split join strip lower upper start end
    first last next prev empty clear public private static const mut self
    while where yield async await bool float double int char list dict map set
    sum min max abs len args argv stack queue push pop sort keys items
    """.split()
)

KEYWORDS = {
    ".sq": set("fn let var if else match for while loop return pub use struct enum trait impl in test break continue assert requires ensures extern const type true false as mut self where".split()),
    ".py": set("def class if elif else for while return import from in not and or is None True False break continue lambda with try except finally pass yield as del global assert".split()),
    ".go": set("func var const type struct interface package import if else for range return switch case default break continue go defer chan map nil true false".split()),
    ".rs": set("fn let mut if else match for while loop return pub use struct enum trait impl in break continue const type true false as self where mod".split()),
}

PAIRS = set("== != <= >= -> => && || :: .. += -= *= /= // ** () [] {} :) ), ], }, ({ }) \", ,\" := ++ -- << >> <- ?. ...".split())

WORD = re.compile(r"[A-Za-z]+")
TOKEN = re.compile(r"\n[ \t]*|[A-Za-z_][A-Za-z0-9_]*|\d+(?:\.\d+)?|\S")


def pieces(ident):
    for part in ident.split("_"):
        for w in re.findall(r"[A-Z]?[a-z]+|[A-Z]+(?![a-z])|\d+", part):
            yield w


def word_cost(w):
    w = w.lower()
    if w.isdigit():
        return -(-len(w) // 3)
    if len(w) <= 4 or (w in COMMON and len(w) <= 8):
        return 1
    return -(-len(w) // 4)


def classify(ident, ext):
    if ident in KEYWORDS[ext]:
        return "keyword"
    if ident[0].isupper() or ident in ("int", "str", "bool", "float", "list", "dict", "string", "i64", "u8", "usize", "Vec"):
        return "type"
    return "name"


def cost(src, ext):
    """(total, by category, by identifier, by punctuation)."""
    total = 0
    cats = collections.Counter()
    idents = collections.Counter()
    puncts = collections.Counter()
    # Blank lines and trailing spaces are layout noise; comments are not code.
    src = re.sub(r"(//|#)[^\n]*", "", src) if ext != ".py" else re.sub(r"#[^\n]*", "", src)
    src = re.sub(r"\n\s*\n", "\n", src.strip("\n"))
    pos = 0
    punct = []
    while pos < len(src):
        m = TOKEN.match(src, pos)
        if m is None:
            pos += 1
            continue
        t = m.group()
        pos = m.end()
        if t[0] == "\n":
            c, kind = 1, "layout"
        elif t[0].isalpha() or t[0] == "_":
            c = sum(word_cost(p) for p in pieces(t)) or 1
            kind = classify(t, ext)
            if kind != "keyword":
                idents[t] += c
        elif t[0].isdigit():
            c, kind = word_cost(t.split(".")[0]) + (1 if "." in t else 0), "literal"
        else:
            # Merge with the previous punctuation character when the pair is common.
            nxt = src[pos : pos + 1]
            two = t + nxt
            if two in PAIRS:
                pos += 1
                t = two
            c, kind = 1, "punct"
            puncts[t] += 1
        total += c
        cats[kind] += c
    return total, cats, idents, puncts


try:
    import tiktoken

    _ENC = tiktoken.get_encoding("cl100k_base")
except Exception:  # not installed, or no vocabulary available offline
    _ENC = None


def load(folder):
    out = {}
    for f in sorted(os.listdir(folder)):
        ext = os.path.splitext(f)[1]
        if ext in KEYWORDS:
            out[os.path.splitext(f)[0]] = (ext, open(os.path.join(folder, f), encoding="utf-8").read())
    return out


def summarize(label, sols, names):
    total = 0
    cats = collections.Counter()
    idents = collections.Counter()
    puncts = collections.Counter()
    for n in names:
        ext, src = sols[n]
        t, c, i, p = cost(src, ext)
        if _ENC is not None:
            t = len(_ENC.encode(src))
        total += t
        cats.update(c)
        idents.update(i)
        puncts.update(p)
    print(f"{label}: {total / len(names):.1f} tokens per task over {len(names)} tasks")
    print("  " + "  ".join(f"{k} {100 * v / total:.0f}%" for k, v in cats.most_common()))
    return total, idents, puncts


def main():
    args = [a for a in sys.argv[1:] if not a.startswith("--")]
    top = int(sys.argv[sys.argv.index("--top") + 1]) if "--top" in sys.argv else 15
    args = [a for a in args if not a.isdigit()]
    if not args:
        sys.exit(__doc__)
    mine = load(args[0])
    base = load(args[1]) if len(args) > 1 else {}
    names = sorted(set(mine) & set(base)) if base else sorted(mine)
    t, idents, puncts = summarize(args[0], mine, names)
    if base:
        summarize(args[1], base, names)
    print(f"\nheaviest names in {args[0]} (tokens, share of total):")
    print("  " + "  ".join(f"{k} {v}" for k, v in idents.most_common(top)))
    print("most common punctuation:")
    print("  " + "  ".join(f"{k} {v}" for k, v in puncts.most_common(top)))


if __name__ == "__main__":
    main()
