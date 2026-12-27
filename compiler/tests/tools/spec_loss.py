#!/usr/bin/env python3
"""Loss check for moves out of spec/siqod.llms.md.

Usage: python compiler/tests/tools/spec_loss.py [REF [FILE]]      (REF defaults to origin/main, FILE to spec/siqod.llms.md)

Takes the file FILE as it is at REF (git show REF:FILE; the full reference, or `spec/core.md` when text moves out of the
core) and checks that nothing of it is lost from the layers on disk (spec/siqod.llms.md, spec/core.md,
spec/topics/*.md):

  1. every identifier-like token (words, `std.x` names, error codes such as E0483, flags such as --bundle-id,
     numbers) occurs in some layer;
  2. every backticked code span occurs verbatim (whitespace normalised) in some layer;
  3. every fenced code block occurs verbatim in some layer;
  4. every sentence, table cell and bullet (split at '. ', '; ' and '|', never inside a code span) occurs verbatim
     in some layer.

A sentence that was shortened on purpose, its content standing in a sheet in other words, is listed in REWORDED
below (a fragment of the old text, where the content lives); the script prints each of them. Exit status 1 when
anything is unaccounted for. Run it whenever text moves out of the full reference.
"""
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]

# Intentional wording changes: (a fragment of the old text, where the same content is now). A sentence of the old
# text that contains the fragment is accepted without a verbatim match; its tokens, code spans and code blocks are
# still checked.
REWORDED = [
    ("`siq api std.fs`, `siq api std.Str`, `siq api std.fs.copy` the signatures of a module, a type, one item", "the intro of the reference, the same three commands, saying that one item has its documentation"),
    ("In scope: `print(x)` (any `Show`)", "the same sentence, with `dbg(x)` added after `print`"),
    ("`with v{..}` (trait `Scope`), effect variables", "the same sentence, with the pointer `siq topic scope` added"),
    ("`Other(path, message)`", "topics/files.md says `Other(path, why)`"),
    ("`b[i] = x`", "topics/collections.md writes `b[i]=x` (no spaces)"),
    ("`comptime embed(\"f.png\")`: a file", "topics/collections.md (`Bytes`), packages.md"),
    ("`Shared.new(x)`: `get()`, `set(x)`, `update(|v| new)`", "topics/tasks.md, same calls in a list of their own"),
    ("`a ** n` is the power (`Int ** Int`", "topics/errors.md has the sentence; the Values bullet keeps the short form"),
    ("Effect variables (lowercase generics)", "topics/errors.md (the same sentence, then the example)"),
    ("`rename`, `write_atomic`, `copy`", "topics/files.md describes each of them"),
    ("`fs.Err` is `NotFound(path)`", "topics/files.md (the same four variants; `Other(path, why)`)"),
    ("`json.Value` (`Null`, `Boolean`", "topics/text.md lists the variants of `json.Value`"),
    ("`write_line(s)`, `l.accept()`", "topics/net.md has every member"),
    ("A window with a picture, keys, mouse", "topics/window.md (Windows, macOS, Linux; keys, mouse, wheel)"),
    ("Sound (`!audio`: `siq topic audio`)", "the same pointers, shorter (`siq topic audio`, `siq topic input`)"),
    ("declares C functions (a trailing `...`: variadic)", "topics/ffi.md, first bullet (with the E0438 rule)"),
    ("Calls need `unsafe { }`, `!ffi !unsafe`", "kept in the Low level line; topics/ffi.md says it in full"),
    ("`\"text\".to_c()`, `Str.from_c(p)`", "topics/ffi.md: `\"text\".to_c()` and `Str.from_c(p)` copy text across"),
    ("`@layout(c)` structs cross by value", "topics/ffi.md, fourth bullet (all the rules)"),
    ("C interop: `siq topic ffi`", "kept in the Low level line"),
    ("`asm(\"...\")` in `unsafe` (x86-64), the SIMD types", "kept in the Low level line (topics/simd.md: `asm` is inside `unsafe { }`)"),
    # Text that left spec/core.md (checked with FILE = spec/core.md).
    ("A closure passed as an argument may change an outer `var`", "siqod.llms.md, the closure bullet (a closure given directly as an argument; E0483 for a kept one)"),
    ("As statements `xs.sort()`, `xs.sort_by(f)`, `xs.reverse()` change `xs`", "siqod.llms.md, the bullet of sort and reverse as statements; core keeps `sort` and `reverse`"),
    ("`a && b`, `!a`", "siqod.llms.md, Common mistakes (the first row)"),
    ("`a and b`, `not a`", "siqod.llms.md, Common mistakes (the first row)"),
    ("`(a,b)=(b,a)`, `for (i,x) in xs.enumerate()`", "siqod.llms.md, Common mistakes (the second row, spaces after the commas)"),
    ("xs.for_each(|x| n+=x)", "siqod.llms.md writes `xs.for_each(|x| total += x)`"),
    ("a kept one (stored, spawned) copies it (E0483)", "siqod.llms.md: a kept closure (stored, returned, `s.spawn`, in a `let`) copies it: E0483"),
    # 9.810 (the first-try findings of an outside run: a regex sheet, room for its pointer in the full reference).
    ("`siq run file.sq -- args`, `siq build file.sq`", "siqod.llms.md writes `siq run f.sq -- args`, `siq build f.sq` (the core has the same line with `f.sq`)"),
    ("a `main` may return an `Int` (the status) or a `Res` (status 1 on `err`)", "siqod.llms.md: `main` may return an `Int` (the status) or a `Res` (1 on `err`)"),
    ("`csv`, `regex`, `date`, `cli`", "siqod.llms.md: the same modules, `regex` last with its own pointer (`siq topic regex`)"),
    ("Library (more: `siq api std.x`, `siq topic collections|text`)", "core.md: the same line, `collections|text|regex`"),
    # 9.448 to 9.452 (the sheet after run 2: every cut has a census number in docs/eval-run2.md and the Log).
    ("\\n \\t \\\\ \\\"", "siqod.llms.md lists the escapes (`\\n \\r \\t \\0 \\\\ \\\" \\'`); the core keeps `\\{` (14, 5, 0 and 6 of the 120 programs of run 2 use `\\n`, `\\t`, `\\\\`, `\\\"`; no compile error of run 2 is an escape error)"),
    ("`max(a,b)`", "core.md and siqod.llms.md write `max` and `gcd` after `min(a,b)`: the same two arguments"),
    ("`gcd(a,b)`", "core.md and siqod.llms.md write `max` and `gcd` after `min(a,b)`: the same two arguments"),
    ("In scope: `args()`", "core.md: the same list, `max` and `gcd` after `min(a,b)`"),
    ("Typed, expression-based", "core.md says `Typed.`; the bullets say that a block's last expression is its value"),
    ("in an expression (`m.keys().sort()`) they give the copy", "core.md: the copies are `sorted() sorted_by(f) reversed()`; topics/collections.md: a temporary gives the copy"),
    ("/// Top level is `main`.", "core.md: the same program with an `else if` arm (9.448)"),
    ("@derive(Eq,Show)", "core.md: the second program without `half` (its `?`, `parse_int` and `Opt` return stay in the bullets; census: `?` in 4 of 120 programs)"),
    ("`if x{`", "siqod.llms.md: the layout bullet keeps `a+b==c` and `}else{` (`if x{` is the same rule)"),
    ("`xs.sort_by(_.1)`", "siqod.llms.md: `xs.sort_by(_.len())` in the `_` bullet shows the form"),
    ("`--target wasm`, ...: `siq topic targets`", "siqod.llms.md: `--target wasm`: `siq topic targets`"),
    ("the call says `f(mut x)`, `x` a `var`) and `own p: T`", "siqod.llms.md: the same sentence with `not a local copy: that is var y=p` (9.449)"),
    ("Use these, not loops:", "siqod.llms.md: the same line without `xs.sort_by(_.1)`"),
    ("`\"{x}\"`, `s.int()`, `n.radix(2)`", "siqod.llms.md, Common mistakes: `s.parse_int()` (`int()` is 0 for a text that is no number)"),
    ("int() parse_int() -> Opt[Int]", "siqod.llms.md: the same block, `int() (0 for no number)`"),
    ("List: len is_empty push pop", "core.md keeps every name of the lists; `parse_int` in the Str line says it reads a sign and not spaces"),
    ("Modules need no `use` (`json.parse(s)`", "core.md: the modules, then the calls that return a `Res`"),
    # 9.530, 9.531, 9.543 (run 2 and demo run 1: the same lines with what the compiler now does).
    ("`for x in list`, `for i in 0..n` (excludes `n`)", "siqod.llms.md: the same bullet with the walks over a `Set` and a `Map` in key order (9.530)"),
    ("a `main` returning a `Res` ends with status 1 on `err`", "siqod.llms.md: the same row, a `main` may return an `Int` (the status) too (9.531)"),
    ("`d.iso()` (`siq api std.x`)", "core.md: the same list; `siq api std.x` stays in the Library line (9.543)"),
    ("List[T]: with_capacity(n)", "siqod.llms.md: the same block with `abs()  bits()` added to the `Float` line (9.543)"),
    ("`fs env time math json task net http regex csv date cli log url base64 hash compress crypto tls png template`)", "core.md: the same list of modules, after a colon"),
    ("Library (more: `siq api std.x`, `siq topic collections|text`):", "core.md: the same line, then a note that a method call keeps its `()`"),
    # The first-try work after run 2: the core states `else if` and the `mut` copy again, W0030 reads foreign spellings.
    ("`siq run f.sq -- args`, `siq check f.sq` (errors carry fixes: `siq fix`), `siq topic list`", "core.md (shorter wording, same facts): the first line, with `siq api std.Str`"),
    ("Library (`siq api std.x`, `siq topic collections|text|regex|recipes`)", "core.md (shorter wording, same facts): the topics are named in the first line"),
    ("No semicolons", "core.md (shorter wording, same facts): `A newline ends a statement`; `;` between statements is read as a line break (W0030)"),
    ("braces make blocks", "core.md (shorter wording, same facts): every example shows it"),
    ("`siq fmt` layout: no indentation or blank lines", "core.md (shorter wording, same facts): `No indentation, no blank lines`"),
    ("a changed one is a `var`)", "core.md (shorter wording, same facts): `var` changes"),
    ("A call `mod.f(..)` needs no `use std.mod` (`E0200` adds it where one does): `fs env time math json task net http csv date`, etc", "core.md (shorter wording, same facts): `Modules need no `use``, with the list, at the end of the library block"),
    ("give a `Res`", "core.md (shorter wording, same facts): the calls of the library block, marked `(->Res)`"),
    ("`fs.exists(p)`, `json.print(v)`, `json.encode(x)`, `d.iso()` (+time)", "core.md (shorter wording, same facts): the library block; `d.iso()` is in topics/time.md"),
    ("Names: `snake_case`, types `PascalCase`, unused `_x`", "core.md (shorter wording, same facts): the same without the colon"),
    ("Reserved: the syntax words here and `const type trait as own requires ensures invariant comptime unsafe extern defer with dyn Self true false`", "core.md (shorter wording, same facts): `const` is in the first bullet"),
    ("Types: `Int` (64-bit), `Float`, `Bool`, `Char`, `Str`, `List[T]`", "core.md (shorter wording, same facts): the same list, the plain types in one code span"),
    ("`\"n={n}\"` interpolates (not `\"n=\"+n`)", "core.md (shorter wording, same facts): the same example after `Text:`"),
    ("bit ops `& | ^ << >> ~`", "core.md (shorter wording, same facts): the operators bullet"),
    ("logic is `and or not`", "core.md (shorter wording, same facts): the operators bullet"),
    ("`xs[i][j]=v`, `xs[i].push(x)` change `xs`", "core.md (shorter wording, same facts): `change in place`"),
    ("`for x in xs`, `for i in 0..n` (`0..=n` inclusive)", "core.md (shorter wording, same facts): the loops bullet"),
    ("Tuples: `(a,b)=(b,a+b)`, `for (i,x) in xs.enumerate()`", "core.md (shorter wording, same facts): the loops bullet"),
    ("`|k,v|` splits a pair", "core.md (shorter wording, same facts): `|k,v|` for a pair"),
    ("`sort_by`, `min_by`, `max_by` take a key", "core.md (shorter wording, same facts): the closures bullet"),
    ("copies are `sorted() sorted_by(f) reversed()`", "core.md (shorter wording, same facts): the closures bullet"),
    ("`mut p:T` parameters change the caller's `var`: `f(mut x)`", "core.md (shorter wording, same facts): the same, next to what to write for a local copy"),
    ("`match` covers every case (`_` the rest", "core.md (shorter wording, same facts): `match` covers every case (`_`; a guard)"),
    ("`?` returns early on `none`/`err` (a `Str` error takes any error's text)", "core.md (shorter wording, same facts): the `match` bullet; siqod.llms.md: where the error type is `Str`, any showable error becomes its text"),
    ("`impl Point{ fn len(self)->Int{..} }`: methods", "core.md (shorter wording, same facts): the same example"),
    ("A `pub` function lists all its effects after the return type", "core.md (shorter wording, same facts): the effects bullet"),
    ("`!panic` inferred)", "core.md (shorter wording, same facts): siqod.llms.md, Effects"),
    ("`test\"name\"{ assert f(1)==2 }` (`siq test f.sq`)", "core.md (shorter wording, same facts): the effects bullet"),
    ("Fixed fixtures: put `@sim(clean)` first (`--sim` injects faults)", "siqod.llms.md, Contracts and tests, and topics/recipes.md"),
    ("call with `()`:", "core.md (shorter wording, same facts): `methods take `()``"),
    ("IO", "core.md writes `io.read_line()` and the other calls in the library block"),
    ("/// Prints the arguments.", "siqod.llms.md: `args()` and `for x in list` are in the bullets; top-level statements are the text below"),
    ("fn sum_to(n:Int)->Int{", "siqod.llms.md: the same block without `sum_to` (the range loop is in the bullets)"),
    ("fn describe_all[T:Describe](xs:List[T])->List[Str]{", "siqod.llms.md: the same block without `describe_all` (a bound is shown by `largest[T:Ord]`)"),
    ("fn isqrt(n:Int)->Int", "siqod.llms.md: `requires`, `ensures`, `invariant`, `test` in the bullets; the whole program is in topics/testing.md"),
    ("for a local copy write `var y=p`", "siqod.llms.md: `var p=p`, the name the compiler's patch uses (E0405)"),
    ("`requires`/`ensures`/`invariant` (pure): checked at compile time for constant inputs, else at run time", "siqod.llms.md: the same bullet with the place of each clause"),
    ("`siq test f.sq` runs `test\"name\"{}`", "siqod.llms.md: the same bullet with a whole test"),
    ("A test with fixed fixtures needs `@sim(clean)`, else", "siqod.llms.md: `@sim(clean)` before it"),
    ("`std.io`: `print(text)`, `eprint(text)`", "siqod.llms.md: the same line without `print`, which needs no module"),
    ("Write blocks compact (as `siq fmt`): no indentation or blank lines", "siqod.llms.md: the same sentence without its first words"),
    ("Everything is an expression", "siqod.llms.md: the last expression of a block is its value"),
    ("the last expression of a block is its value", "siqod.llms.md: the same with a capital"),
    ("`std.env`: `args()->List[Str]`, `get(name)->Opt[Str]`", "siqod.llms.md: `get` on the `std.proc` line; `args()` is in scope"),
    ("`std.net`: `connect(host,port)`, `listen(host,port)`", "topics/net.md, and the pointer `TCP` in siqod.llms.md"),
    ("Whole examples (CSV import, `net.fake` clients, server state): `siq topic recipes`", "siqod.llms.md: `Whole examples`; the sheet's title lists them"),
    ("retry with a fake clock: `siq topic time`", "topics/recipes.md, first line"),
    ("`a&&b||!c` is `a and b or not c`", "siqod.llms.md, Not Siqod: the same with W0030"),
]

PIPE = "\x01"  # stands for an escaped pipe inside a table cell


def norm(s):
    return re.sub(r"\s+", " ", s).strip()


def old_text(ref, path="spec/siqod.llms.md"):
    out = subprocess.run(["git", "show", f"{ref}:{path}"], cwd=ROOT, capture_output=True, check=True)
    return out.stdout.decode("utf-8").replace("\r\n", "\n")


def layers():
    texts = {}
    files = ["spec/siqod.llms.md", "spec/core.md"]
    files += sorted(str(p.relative_to(ROOT)).replace("\\", "/") for p in (ROOT / "spec/topics").glob("*.md"))
    for f in files:
        texts[f] = (ROOT / f).read_text(encoding="utf-8").replace("\r\n", "\n")
    return texts


TOKEN = re.compile(r"--[a-z][\w-]*|E\d{4}|[A-Za-z_][A-Za-z0-9_]*|\d[\d,.]*")


def split_blocks(text):
    """(prose, blocks): the text outside fences, the fenced blocks."""
    prose, blocks, cur, inside = [], [], [], False
    for line in text.split("\n"):
        if line.startswith("```"):
            if inside:
                blocks.append("\n".join(cur))
                cur = []
            inside = not inside
            continue
        (cur if inside else prose).append(line)
    return "\n".join(prose), blocks


def units(prose):
    """Sentences, bullets and table cells; a split never falls inside a code span."""
    out = []
    for line in prose.split("\n"):
        line = re.sub(r"^\s*(- |#+ )", "", line).replace("\\|", PIPE)
        parts, buf, tick = [], "", False
        for i, c in enumerate(line):
            if c == "`":
                tick = not tick
            if not tick and c == "|":
                parts.append(buf)
                buf = ""
                continue
            buf += c
            if not tick and c in ".;" and (i + 1 == len(line) or line[i + 1] == " ") and not buf.endswith("..."):
                parts.append(buf)
                buf = ""
        parts.append(buf)
        out += [norm(p.replace(PIPE, "|")).rstrip(".;") for p in parts if re.search(r"[A-Za-z]", p)]
    return out


def main():
    ref = sys.argv[1] if len(sys.argv) > 1 else "origin/main"
    path = sys.argv[2] if len(sys.argv) > 2 else "spec/siqod.llms.md"
    old = old_text(ref, path)
    new = layers()
    haystack = norm("\n".join(new.values()).replace("\\|", "|"))
    new_tokens = set(TOKEN.findall("\n".join(new.values())))

    prose, blocks = split_blocks(old)
    bad = []
    reworded = []

    tokens = sorted(set(TOKEN.findall(old)))
    for t in tokens:
        if t not in new_tokens:
            hit = [w for frag, w in REWORDED if t in TOKEN.findall(frag)]
            if hit:
                reworded.append((t, hit[0]))
            else:
                bad.append(("token", t))

    spans = sorted(set(norm(s.replace("\\|", "|")) for s in re.findall(r"`([^`\n]+)`", prose)))
    for s in spans:
        if s not in haystack:
            hit = [w for frag, w in REWORDED if s in frag]
            if hit:
                reworded.append((f"`{s}`", hit[0]))
            else:
                bad.append(("code span", s))

    for b in blocks:
        if norm(b) not in haystack:
            hit = [w for frag, w in REWORDED if frag in norm(b)]
            if hit:
                reworded.append((norm(b).split(" ")[0] + " ...", hit[0]))
                continue
            bad.append(("code block", b.split("\n")[0] + " ..."))

    us = units(prose)
    for u in us:
        if u in haystack:
            continue
        hit = [w for frag, w in REWORDED if frag in u]
        if hit:
            reworded.append((u, hit[0]))
        else:
            bad.append(("sentence", u))

    print(f"old text: {len(old)} characters ({ref}); new full reference: {len(new['spec/siqod.llms.md'])}, core: {len(new['spec/core.md'])}")
    print(f"checked {len(tokens)} tokens, {len(spans)} code spans, {len(blocks)} code blocks, {len(us)} sentences and cells")
    for u, w in reworded:
        print(f"REWORDED  {u[:110]}{'...' if len(u) > 110 else ''}\n          now: {w}")
    for kind, what in bad:
        print(f"UNACCOUNTED {kind}: {what}")
    print(f"unaccounted: {len(bad)}; intentionally reworded: {len(reworded)}")
    sys.exit(1 if bad else 0)


if __name__ == "__main__":
    main()
