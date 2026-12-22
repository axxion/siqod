"""Offline checks of the Siqod VS Code extension. Run: python -I editors/vscode/tests/check_grammar.py

What it checks (standard library only, nothing runs inside VS Code):
  1. every JSON file of the extension parses and package.json points at files that exist;
  2. every regular expression of the grammar compiles with Python `re` (the grammar uses only syntax that
     Python and Oniguruma, the engine of VS Code, read the same way: classes, groups, lookahead, fixed lookbehind);
  3. every keyword of the lexer, every attribute the resolver knows, every effect, every builtin type and builtin
     value appears as a whole word in the grammar (so a keyword added to the compiler and not here fails);
  4. a small TextMate-subset engine tokenizes every `.sq` file of `examples/` and `corpus/`: the engine stack is
     empty at the end of every line (no string or interpolation runs away) and no token is `invalid`;
  5. fixed lines get the scopes the extension promises (effects, attributes, escapes, interpolation, ...);
  6. the problem matchers read the real output format of `siq check --brief` (lines recorded from the compiler);
  7. the licence expression of the repository is in package.json and LICENSE.
Differences between this engine and the real one (Oniguruma, vscode-textmate) are NOT covered: scope names are what
the grammar assigns, not what a theme paints.
"""
import json
import re
import sys
from pathlib import Path

EXT = Path(__file__).resolve().parent.parent
ROOT = EXT.parent.parent
EXPRESSION = "(Apache-2.0 WITH LLVM-exception) OR MIT"
failures = []


def fail(msg):
    failures.append(msg)
    print("FAIL:", msg)


def load(rel):
    return json.loads((EXT / rel).read_text(encoding="utf-8"))


# ---- 1. JSON files and the paths in package.json
pkg = load("package.json")
for rel in ["language-configuration.json", "syntaxes/siqod.tmLanguage.json", "snippets/siqod.json"]:
    try:
        load(rel)
    except Exception as e:  # noqa: BLE001
        fail(f"{rel}: {e}")
c = pkg["contributes"]
for key in ("grammars", "snippets"):
    for entry in c[key]:
        if not (EXT / entry["path"]).is_file():
            fail(f"package.json {key}: {entry['path']} does not exist")
for entry in c["languages"]:
    if not (EXT / entry["configuration"]).is_file():
        fail(f"package.json languages: {entry['configuration']} does not exist")
if c["languages"][0]["id"] != "siqod" or c["languages"][0]["extensions"] != [".sq"]:
    fail("language id or extension changed")
if pkg["engines"]["vscode"] != "^1.80.0":
    fail("engines.vscode is not ^1.80.0")
for banned in ("main", "dependencies", "devDependencies", "scripts", "activationEvents"):
    if banned in pkg:
        fail(f"package.json has `{banned}`: the extension must stay declarative")

# ---- 2. regexes compile
grammar = load("syntaxes/siqod.tmLanguage.json")
regexes = []


def walk(node):
    if isinstance(node, dict):
        for k in ("match", "begin", "end"):
            if k in node and isinstance(node[k], str):
                regexes.append(node[k])
        for v in node.values():
            walk(v)
    elif isinstance(node, list):
        for v in node:
            walk(v)


walk(grammar)
for rx in regexes:
    try:
        re.compile(rx)
    except re.error as e:
        fail(f"regex does not compile: {rx!r}: {e}")
for rx in json.loads(json.dumps([m["regexp"] for m in c["problemMatchers"] if "regexp" in m] +
                                [m["pattern"]["regexp"] for m in c["problemMatchers"]])):
    re.compile(rx)
all_rx = "\n".join(regexes)


def in_grammar(word):
    return re.search(r"(?<![A-Za-z0-9_])" + re.escape(word) + r"(?![A-Za-z0-9_])", all_rx) is not None


# ---- 3. the lists of the compiler are in the grammar
def src(rel):
    return (ROOT / "selfhost" / "src" / rel).read_text(encoding="utf-8")


def fn_body(text, header):
    i = text.index(header)
    return text[i:text.index("\n}\n", i)]


lexer_kw = re.findall(r'^"([A-Za-z]+)"=>"[A-Za-z]+"$', fn_body(src("lexer.sq"), "fn keyword(s:Str)->Str{"), re.M)
if len(lexer_kw) < 40:
    fail(f"only {len(lexer_kw)} keywords read from lexer.sq: the extraction is broken")


def str_list(text, header):
    body = fn_body(text, header)
    body = body[body.index("{") + 1:].strip()
    if re.fullmatch(r"[A-Z_]+", body):  # the list is a constant of the same file
        const = re.search(r"^(?:pub )?const " + body + r"\s*:[^=]*=\s*(\[[^\]]*\])", text, re.M)
        body = const.group(1) if const else ""
    return re.findall(r'"([^"]+)"', body[body.find("["):])


lists = {
    "keyword (lexer.sq)": lexer_kw,
    "attribute (resolver.sq)": str_list(src("resolver.sq"), "fn known_attrs()"),
    "effect (resolver.sq)": str_list(src("resolver.sq"), "fn effect_names()"),
    "builtin type (builtins.sq)": str_list(src("builtins.sq"), "pub fn builtin_types()"),
    "builtin value (builtins.sq)": str_list(src("builtins.sq"), "pub fn builtin_values()"),
}
for what, words in lists.items():
    if not words:
        fail(f"no {what} read")
    for w in words:
        if not in_grammar(w):
            fail(f"{what} `{w}` is missing from the grammar")
print({k: len(v) for k, v in lists.items()})


# ---- 4/5. a TextMate-subset engine
repo = grammar["repository"]


def flat(patterns):
    out = []
    for p in patterns:
        if "include" in p:
            ref = repo[p["include"][1:]]
            out.extend(flat(ref["patterns"]) if "patterns" in ref and "match" not in ref and "begin" not in ref else flat([ref]))
        else:
            out.append(p)
    return out


def tokenize_line(line, stack):
    """stack: list of rule dicts that opened (begin/end). Returns (tokens, stack); tokens are (lo, hi, scope)."""
    toks = []
    pos = 0
    while pos <= len(line):
        rule = stack[-1] if stack else None
        cands = flat(rule.get("patterns", [])) if rule else flat(grammar["patterns"])
        best = None  # (start, order, kind, rule, match)
        if rule:
            m = re.compile(rule["end"]).search(line, pos)
            if m:
                best = (m.start(), -1, "end", rule, m)
        for i, p in enumerate(cands):
            rx = p.get("match") or p.get("begin")
            m = re.compile(rx).search(line, pos)
            if m and (best is None or (m.start(), i) < (best[0], best[1])):
                if m.end() == m.start() and "begin" not in p and "end" not in p:
                    continue
                best = (m.start(), i, "begin" if "begin" in p else "match", p, m)
        if best is None:
            break
        start, _, kind, p, m = best
        scope = p.get("name", "")
        if kind == "match":
            if m.end() > m.start():
                toks.append((m.start(), m.end(), scope))
                for g, cap in p.get("captures", {}).items():
                    g = int(g)
                    if m.group(g) is not None and "name" in cap:
                        toks.append((m.start(g), m.end(g), cap["name"]))
            pos = max(m.end(), pos + (1 if m.end() == m.start() else 0))
        elif kind == "begin":
            stack.append(p)
            if m.end() > m.start():
                toks.append((m.start(), m.end(), scope + " begin"))
            if m.end() == m.start() and m.start() == pos and stack.count(p) > 3:
                break
            pos = m.end()
        else:
            stack.pop()
            if m.end() > m.start():
                toks.append((m.start(), m.end(), p.get("name", "") + " end"))
            pos = m.end()
            if m.end() == m.start() and m.start() >= len(line):
                break
    return toks, stack


def tokenize(text):
    stack, out = [], []
    for ln, line in enumerate(text.split("\n")):
        toks, stack = tokenize_line(line, stack)
        out.append((line, toks, list(stack)))
        stack = list(stack)
    return out


files = sorted(list((ROOT / "examples").rglob("*.sq")) + list((ROOT / "corpus").rglob("*.sq")))
lines_total = tokens_total = 0
for f in files:
    for n, (line, toks, st) in enumerate(tokenize(f.read_text(encoding="utf-8")), 1):
        lines_total += 1
        tokens_total += len(toks)
        if st:
            fail(f"{f.relative_to(ROOT)}:{n}: the engine stack is not empty at the end of the line: {line!r}")
            break
        for lo, hi, scope in toks:
            if "invalid" in scope:
                fail(f"{f.relative_to(ROOT)}:{n}: invalid token {line[lo:hi]!r}")
print(f"tokenized {len(files)} files, {lines_total} lines, {tokens_total} tokens")


def scopes_of(line):
    toks, _ = tokenize_line(line, [])
    return [(line[lo:hi], s) for lo, hi, s in toks]


def expect(line, text, scope):
    got = scopes_of(line)
    if not any(t == text and scope in s for t, s in got):
        fail(f"{line!r}: expected {text!r} as {scope}; got {got}")


expect('pub fn main()!io{', "main", "entity.name.function")
expect('pub fn main()!io{', "!io", "storage.modifier.effect")
expect('fn f()->Str!fs !net{', "!net", "storage.modifier.effect")
expect('fn f()!env:args{', "!env:args", "storage.modifier.effect")
expect('@derive(Eq,Show)', "@derive", "entity.other.attribute-name")
expect('@sim(clean)', "@sim", "entity.other.attribute-name")
expect('test "adds" {', "test", "keyword.control.test")
expect('let test=1', "1", "constant.numeric.integer")
expect('let s="a\\n{x}"', "\\n", "constant.character.escape")
expect('let s="a\\{b"', "\\{", "constant.character.escape")
expect('let s="v={x+1}"', "{", "meta.interpolation")
expect('let s="v={x+1}"', "1", "constant.numeric.integer")
expect('let s="bad\\q"', "\\q", "invalid.illegal.escape")
expect("let c='\\u{1F600}'", "'\\u{1F600}'", "string.quoted.single")
expect('// note', "// note", "comment.line.double-slash")
expect('/// doc', "/// doc", "comment.line.documentation")
expect("let x=0xFF_ff", "0xFF_ff", "constant.numeric.hex")
expect('let x=1.5e-3', "1.5e-3", "constant.numeric.float")
expect('for i in 0..=9{', "..=", "keyword.operator.range")
expect('a!=b', "!=", "keyword.operator.comparison")
expect('let v:List[Int]=[]', "List", "support.type.builtin")
expect('let p:Point=x', "Point", "entity.name.type")
expect('const MAX_SIZE:Int=3', "MAX_SIZE", "variable.other.constant")
expect('x and not y', "not", "keyword.operator.word")
expect('f(x)?', "?", "keyword.operator.try")
expect('xs.map(|x|x*2)', "map", "entity.name.function.call")

# ---- 6. the problem matchers against the recorded output of `siq check --brief`
by_name = {m["name"]: re.compile(m["pattern"]["regexp"]) for m in c["problemMatchers"]}
recorded = [
    ("siqod", "bad.sq:7:1 E0430 non-exhaustive match on `Shape`: `Rect { .. }` not covered | fix @7:13 +", ("bad.sq", "7", "1", "E0430")),
    ("siqod", "bad.sq:11:11 E0400 mismatched types: expected `Int`, found `Str`", ("bad.sq", "11", "11", "E0400")),
    ("siqod", "C:/work/bad.sq:11:11 E0400 mismatched types", ("C:/work/bad.sq", "11", "11", "E0400")),
    ("siqod-warning", "w.sq:2:7 W0008 (warning) `'\\'` is not the character backslash | fix '\\'=>'\\\\'", ("w.sq", "2", "7", "W0008")),
]
for name, text, want in recorded:
    m = by_name[name].match(text)
    if not m or m.groups()[:4] != want:
        fail(f"problem matcher {name} on {text!r}: {m and m.groups()}")
for name, text in [("siqod", "ok"), ("siqod", "w.sq:2:7 W0008 (warning) x"), ("siqod-warning", "bad.sq:7:1 E0430 x")]:
    if by_name[name].match(text):
        fail(f"problem matcher {name} must not match {text!r}")

# ---- 7. licence
if pkg.get("license") != EXPRESSION:
    fail("package.json license is not the repository expression")
if EXPRESSION not in (EXT / "LICENSE").read_text(encoding="utf-8"):
    fail("LICENSE does not carry the repository expression")
readme = (EXT / "README.md").read_text(encoding="utf-8")
if EXPRESSION not in readme:
    fail("README.md does not carry the repository expression")

if failures:
    print(f"{len(failures)} failure(s)")
    sys.exit(1)
print("ok")
