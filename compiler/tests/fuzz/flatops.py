#!/usr/bin/env python3
"""Random operation sequences on `List[Struct]` for the flat layout (9.20 S1b): the interpreter (boxed elements) is the oracle,
native code built with `--flat-lists` (rows and pairs of rows in the list) and without the optimizer, and with `--no-flat-lists` (boxed elements, also with `SIQ_ROOM=1`), must print the same.

    python flatops.py --siq PATH --work DIR [--seeds FIRST COUNT] [--jobs 4]

A program has structs of one to six fields (Int, I16, U8, Float, F32, Bool, Char and Str, whose texts are made while the program runs, so that they are counted), two or three lists of each that start
equal and are updated through aliases (`let b = a` then a change of one of them), and a random sequence of: push of a literal, of an
element read from a list, insert, remove, pop, set, a field update, a compound update, a swap of two elements, a slice, `+`,
`extend`-like loops, `reverse`, `sort_by` on one field, `clear`, a list handed to a function that changes its copy, a list captured by
a closure, `List.with_capacity`; lists of pairs `(Int, S)` and `(S, S)` that are kept (the flat tuples: `enumerate`, `zip`, a push, a store, a remove, an alias, a
slice); lists of tuples with a scalar behind a struct, `(S, Int)`, `(Int, S, Float)` and `(S, Bool, S)`, whose scalar parts are also read alone (the word of such
a part in the row is not its number) and whose parts are updated one by one (`xs[i].1 = ..`, `xs[i].0.f = ..`, `xs[i].0 = ..`); an element that only some branches use; loops that fill one or two lists on every way round or on some, up to
9,000 times, whose room is made before the loop where the rounds are counted; and an element handed to functions that are not inlined, which read it, store it, or change and empty its list first. After every few steps every list is printed. Operations that would trap are guarded by length tests,
so a program ends normally (a trap would end the comparison at the same place on both sides and prints the message).
"""
import argparse
import concurrent.futures
import os
import random
import shutil
import subprocess
import sys

IS_WIN = os.name == 'nt'

FIELD_TYPES = [
    ('Int', lambda r: str(r.randint(-5, 50))),
    ('I16', lambda r: str(r.randint(-300, 300))),
    ('U8', lambda r: str(r.randint(0, 255))),
    ('Float', lambda r: r.choice(['0.5', '-1.25', '3.0', '-0.0', '100.5', '0.1'])),
    ('F32', lambda r: r.choice(['0.5', '-1.5', '2.0', '0.25', '8.0'])),
    ('Bool', lambda r: r.choice(['true', 'false'])),
    ('Char', lambda r: "'" + r.choice('abcxyz') + "'"),
    ('Str', lambda r: f'text({r.randint(0, 9)})'),
    ('Str', lambda r: r.choice(['text(3)', 'text(12)', '"lit"', '""'])),
]
TEXT = "fn text(n: Int) -> Str {\n    var s = \"t\"\n    for i in 0..n % 4 + 1 {\n        s += \"{(n * 7 + i) % 10}\"\n    }\n    s\n}\n\nfn glue(a: Str, b: Str) -> Str {\n    if a.len() + b.len() > 9 { b } else { a + b }\n}\n"
NUM = ('Int', 'I16', 'U8', 'Float', 'F32')


class Gen:
    def __init__(self, seed):
        self.r = random.Random(seed)
        self.lines = []
        self.structs = []

    def make_structs(self):
        r = self.r
        for k in range(r.randint(1, 3)):
            n = r.choice([1, 1, 2, 3, 4, 6])
            fields = [(f'f{i}', r.choice(FIELD_TYPES)) for i in range(n)]
            self.structs.append((f'S{k}', fields))
        # One struct at least has more than one field and no text: only the row of such a struct is a part of a flat tuple, and only a
        # struct of more than one word moves the parts behind it.
        plain = [t for t in FIELD_TYPES if t[0] != 'Str']
        k = r.randrange(len(self.structs))
        self.structs[k] = (f'S{k}', [(f'f{i}', r.choice(plain)) for i in range(r.randint(2, 5))])

    def comb(self, ft, a, b):
        """An expression of the type `ft` made of `a` and `b` (no overflow, so a program does not trap)."""
        if ft in ('Int', 'I16', 'U8'):
            return f"{a} ^ {b}"
        if ft in ('Float', 'F32'):
            return f"{a} + {b}"
        if ft == 'Bool':
            return f"{a} and {b}"
        if ft == 'Str':
            return f"glue({a}, {b})"
        return b

    def lit(self, st):
        name, fields = st
        return f"{name} {{ " + ", ".join(f"{f}: {t[1](self.r)}" for f, t in fields) + " }"

    def decl(self):
        out = [TEXT]
        for name, fields in self.structs:
            out.append(f"struct {name} {{\n" + "".join(f"    {f}: {t[0]}\n" for f, t in fields) + "}\n")
            out.append(f"fn show_{name.lower()}(xs: List[{name}]) -> Str {{\n    var s = \"\"\n    for i in 0..xs.len() {{\n        s = \"{{s}}(\" + "
                       + ' + "," + '.join(f"\"{{xs[i].{f}}}\"" for f, _ in fields)
                       + " + \")\"\n    }\n    \"{xs.len()}:{s}\"\n}\n")
            def parts(e):
                return ' + "," + '.join(f"\"{{{e}.{f}}}\"" for f, _ in fields)
            for kind, ty, text in (('p', f'(Int, {name})', '"{xs[i].0}" + ":" + ' + parts('xs[i].1')), ('q', f'({name}, {name})', parts('xs[i].0') + ' + ":" + ' + parts('xs[i].1'))):
                out.append(f"fn show{kind}_{name.lower()}(xs: List[{ty}]) -> Str {{\n    var s = \"\"\n    for i in 0..xs.len() {{\n        s = \"{{s}}(\" + {text} + \")\"\n    }}\n    \"{{xs.len()}}:{{s}}\"\n}}\n")
            for kind, ty, text, alone in (
                    ('u', f'({name}, Int)', parts('xs[i].0') + ' + ":{xs[i].1}"', ['1']),
                    ('v', f'(Int, {name}, Float)', '"{xs[i].0}:" + ' + parts('xs[i].1') + ' + ":{xs[i].2}"', ['0', '2']),
                    ('w', f'({name}, Bool, {name})', parts('xs[i].0') + ' + ":{xs[i].1}:" + ' + parts('xs[i].2'), ['1'])):
                # the parts with the structs, then the scalar parts and one field of each struct alone
                out.append(f"fn show{kind}_{name.lower()}(xs: List[{ty}]) -> Str {{\n    var s = \"\"\n    for i in 0..xs.len() {{\n        s = \"{{s}}(\" + {text} + \")\"\n    }}\n"
                           + "".join(f"    for i in 0..xs.len() {{\n        s = \"{{s}} {{xs[i].{k}}}\"\n    }}\n" for k in alone)
                           + f"    \"{{xs.len()}}:{{s}}\"\n}}\n")
            nf = [f for f, t in fields if t[0] in NUM or t[0] == 'Str']
            # a function that changes its copy
            if nf:
                f = nf[0]
                out.append(f"fn touch_{name.lower()}(xs: List[{name}], k: Int) -> List[{name}] {{\n    var ys = xs\n    if ys.len() > 0 {{\n        ys[k % ys.len()].{f} = ys[0].{f}\n    }}\n    ys\n}}\n")
            else:
                out.append(f"fn touch_{name.lower()}(xs: List[{name}], k: Int) -> List[{name}] {{\n    var ys = xs\n    ys\n}}\n")
            # functions that call themselves (so they stay calls) with an element: read, stored, and read again after its list was changed and emptied
            some = self.r.sample(fields, self.r.randint(1, len(fields)))
            text = ' + "," + '.join(f"\"{{e.{f}}}\"" for f, _ in some)
            f, t = self.r.choice(fields)
            low = name.lower()
            out.append(f"fn read_{low}(n: Int, e: {name}, d: {name}) -> Str {{\n    if n <= 0 {{ {text} + \"|{{d.{f}}}\" }} else {{ read_{low}(n - 1, d, e) + \"{{e.{f}}}\" }}\n}}\n")
            # a recursion that takes a new element at each level and reads the one it had afterwards
            out.append(f"fn next_{low}(xs: List[{name}], e: {name}, n: Int) -> Str {{\n    if n <= 0 {{\n        return {text}\n    }}\n    let s = next_{low}(xs, xs[(n * 5) % xs.len()], n - 1)\n    s + \"{{e.{f}}}\" + {text}\n}}\n")
            out.append(self.fill(low, name, fields))
            out.append(f"fn store_{low}(mut xs: List[{name}], e: {name}, n: Int) {{\n    if n > 0 {{\n        store_{low}(mut xs, e, n - 1)\n    }} else if xs.len() < 14 {{\n        xs.push(e)\n    }} else {{\n        xs[n + 1] = e\n    }}\n}}\n")
            out.append(f"fn spoil_{low}(mut xs: List[{name}], e: {name}, n: Int) -> Str {{\n    if n > 0 {{\n        xs[xs.len() - 1] = xs[0]\n        xs[0].{f} = {t[1](self.r)}\n        return spoil_{low}(mut xs, e, n - 1)\n    }}\n    xs.clear()\n    for i in 0..5 {{\n        xs.push({self.lit((name, fields))})\n    }}\n    {text}\n}}\n")
        return "\n".join(out)

    def fill(self, low, name, fields):
        """A function that fills lists in a loop whose number of rounds may be known: the room for them is made before it (`opt_room`), and wrong room must not show."""
        r = self.r
        start = r.choice(['0', '0', '1', 'k', '-2'])
        end = r.choice(['n', 'n', 'n - k', 'xs.len()', '2 * k'])
        head = r.choice([f"for i in {start}..{end}", f"for i in {start}..{end}", f"var i = {start}\n    while i < {end}"])
        step = "            i += 1\n" if head.startswith('var') else ""
        test = r.choice(['i % 3 != 0', 'i % 50 == 7', 'i > 5', 'i < 0', 'true'])
        way = r.choice(['all', 'some', 'two', 'two', 'both', 'twice', 'inner', 'stop', 'reads', 'later', 'keeps'])
        e = "xs[(i.abs() * 7 + i.abs() / 5) % xs.len()]"
        body = {
            'all': f"a.push({e})\n",
            'some': f"if {test} {{\n            a.push({e})\n        }}\n",
            'two': f"if {test} {{\n            a.push({e})\n        }} else {{\n            b.push({e})\n        }}\n",
            'both': f"a.push({e})\n        if {test} {{\n            b.push(xs[0])\n        }}\n",
            'twice': f"a.push({e})\n        if {test} {{\n            a.push(xs[0])\n        }}\n",
            'inner': f"for j in 0..i % 3 {{\n            a.push(xs[j % xs.len()])\n        }}\n        b.push({e})\n",
            'stop': f"if {test} {{\n            a.push({e})\n        }}\n        if a.len() > 9 + k {{\n            break\n        }}\n",
            'reads': f"if {test} {{\n            a.push({e})\n        }}\n        if a.len() > 1 {{\n            b.push(a[a.len() - 2])\n        }}\n",
            'later': f"let e = {e}\n        if not ({test}) {{\n            continue\n        }}\n        a.push(e)\n",
            'keeps': f"a.push({e})\n        if i % 700 == 3 {{\n            b = a\n        }}\n",
        }[way]
        if step:
            body = body.replace("continue", "i += 1\n            continue").replace("break", "break") + "        i += 1\n"
        f = fields[-1][0]
        outer = r.random() < 0.3
        loop = f"    {head} {{\n        {body}    }}\n"
        if outer:
            loop = "    for turn in 0..2 {\n        a = []\n" + loop.replace("\n    ", "\n        ").replace("    " + head, "        " + head, 1).rstrip() + "\n        s += \"{turn} {a.len()};\"\n    }\n"
        return (f"fn fill_{low}(xs: List[{name}], n: Int, k: Int) -> Str {{\n    var s = \"\"\n    var a: List[{name}] = {r.choice(['[]', '[]', '[xs[0]]'])}\n    var b: List[{name}] = {r.choice(['[]', '[]', '[xs[0], xs[xs.len() - 1]]'])}\n{loop}"
                f"    let c = a\n    if k % 2 == 0 {{\n        a.push(xs[0])\n        b.push(xs[xs.len() - 1])\n    }}\n"
                f"    for l in [a, b, c] {{\n        s += \"{{l.len()}}:\"\n        for i in 0..l.len() {{\n            if i < 3 or i % 611 == 5 or i + 2 >= l.len() {{\n                s += \"{{l[i].{f}}},{{l[i].{fields[0][0]}}} \"\n            }}\n        }}\n    }}\n    s\n}}\n")

    def program(self):
        r = self.r
        self.make_structs()
        body = []
        names = {}
        for st in self.structs:
            n = st[0]
            names[n] = ['a', 'b', 'c']
            body.append(f"    var {n.lower()}a: List[{n}] = [{', '.join(self.lit(st) for _ in range(r.randint(0, 4)))}]")
            body.append(f"    var {n.lower()}b: List[{n}] = {n.lower()}a")
            body.append(f"    var {n.lower()}c: List[{n}] = List.with_capacity({r.randint(0, 6)})")
            body.append(f"    var {n.lower()}p: List[(Int, {n})] = []")
            body.append(f"    var {n.lower()}q: List[({n}, {n})] = []")
            body.append(f"    var {n.lower()}u: List[({n}, Int)] = [({self.lit(st)}, {r.randint(-9, 99)})]")
            body.append(f"    var {n.lower()}v: List[(Int, {n}, Float)] = [({r.randint(-9, 99)}, {self.lit(st)}, 0.75)]")
            body.append(f"    var {n.lower()}w: List[({n}, Bool, {n})] = [({self.lit(st)}, true, {self.lit(st)})]")
        steps = r.randint(25, 60)
        for step in range(steps):
            st = r.choice(self.structs)
            n = st[0]
            L = [f"{n.lower()}{x}" for x in 'abc']
            x = r.choice(L)
            y = r.choice(L)
            name, fields = st
            op = r.randint(0, 47)
            P, Q = f"{n.lower()}p", f"{n.lower()}q"
            U, V, W = (f"{n.lower()}{x}" for x in 'uvw')
            k = r.randint(0, 7)
            if op == 0:
                body.append(f"    {x}.push({self.lit(st)})")
            elif op == 1:
                body.append(f"    if {y}.len() > 0 {{\n        {x}.push({y}[{k} % {y}.len()])\n    }}")
            elif op == 2:
                body.append(f"    {x}.insert({k} % ({x}.len() + 1), {self.lit(st)})")
            elif op == 3:
                body.append(f"    if {x}.len() > 0 {{\n        let e = {x}.remove({k} % {x}.len())\n        {y}.push(e)\n    }}")
            elif op == 4:
                body.append(f"    let p{step} = {x}.pop()\n    match p{step} {{\n        some(v) => {y}.push(v)\n        none => {{}}\n    }}")
            elif op == 5:
                body.append(f"    if {x}.len() > 0 {{\n        {x}[{k} % {x}.len()] = {self.lit(st)}\n    }}")
            elif op == 6:
                f, t = r.choice(fields)
                body.append(f"    if {x}.len() > 0 {{\n        {x}[{k} % {x}.len()].{f} = {t[1](r)}\n    }}")
            elif op == 7:
                nf = [f for f, t in fields if t[0] in NUM]
                if nf:
                    f = r.choice(nf)
                    body.append(f"    if {x}.len() > 0 {{\n        {x}[{k} % {x}.len()].{f} += {x}[0].{f}\n    }}")
            elif op == 8:
                body.append(f"    if {x}.len() > 1 {{\n        let i{step} = {k} % {x}.len()\n        let j{step} = ({k} + 1) % {x}.len()\n        let t{step} = {x}[i{step}]\n        {x}[i{step}] = {x}[j{step}]\n        {x}[j{step}] = t{step}\n    }}")
            elif op == 9:
                body.append(f"    if {x}.len() > 2 {{\n        {y} = {x}[1..{x}.len()]\n    }}")
            elif op == 10:
                body.append(f"    {y} = {x} + {y}\n    if {y}.len() > 12 {{\n        {y} = {y}[0..6]\n    }}")
            elif op == 11:
                body.append(f"    {x}.reverse()")
            elif op == 12:
                nf = [f for f, t in fields if t[0] in ('Int', 'I16', 'U8', 'Str')]
                if nf:
                    f = nf[0]
                    body.append(f"    {x}.sort_by_mut(|p| p.{f})")
            elif op == 13:
                body.append(f"    if {x}.len() > {k + 2} {{\n        {x}.clear()\n    }}")
            elif op == 14:
                body.append(f"    {y} = touch_{name.lower()}({x}, {k})")
            elif op == 15:
                body.append(f"    {y} = {x}")
            elif op == 16:
                body.append(f"    let cl{step} = || {x}.len()\n    {y}.push({self.lit(st)})\n    print(\"cl {{cl{step}()}} {{{y}.len()}}\")")
            elif op == 17:
                body.append(f"    for q in {x} {{\n        if {y}.len() < 14 {{\n            {y}.push(q)\n        }}\n    }}")
            elif op == 18:
                f, t = r.choice(fields)
                body.append(f"    for i in 0..{x}.len() {{\n        {x}[i].{f} = {t[1](r)}\n    }}")
            elif op == 19:
                body.append(f"    if {x}.len() > 3 {{\n        {x}.insert(0, {x}[{x}.len() - 1])\n        let _gone = {x}.remove({x}.len() - 1)\n    }}")
            elif op == 20:
                body.append(f"    if {x}.len() > 0 and {y}.len() > 0 {{\n        {x}[0] = {y}[{y}.len() - 1]\n        {y}[0] = {x}[{x}.len() - 1]\n    }}")
            elif op == 21:
                body.append(f"    var w{step} = {x}\n    for i in 0..3 {{\n        w{step}.push({self.lit(st)})\n    }}\n    {y} = w{step}")
            elif op == 22:
                body.append(f"    if {x}.len() > 1 {{\n        let (lo, hi) = ({x}[0], {x}[{x}.len() - 1])\n        {x}[0] = hi\n        {x}[{x}.len() - 1] = lo\n    }}")
            elif op == 23:
                # 9.20 S1c: a struct carried through a loop and built from the elements read (the optimizer splits it into scalars)
                comb = ", ".join(f"{f}: {self.comb(t[0], f'acc{step}.{f}', f'c.{f}')}" for f, t in fields)
                body.append(f"    if {x}.len() > 0 {{\n        var acc{step} = {x}[0]\n        for i in 1..{x}.len() {{\n            let c = {x}[i]\n            acc{step} = {name} {{ {comb} }}\n        }}\n        {y}.push(acc{step})\n    }}")
            elif op == 24:
                # an element read, pushed, and read again by fields afterwards (more than one use)
                f = fields[0][0]
                body.append(f"    if {x}.len() > 0 {{\n        let e{step} = {x}[{k} % {x}.len()]\n        {y}.push(e{step})\n        print(\"e {{e{step}.{f}}}\")\n    }}")
            elif op == 25:
                # a struct built from the fields of two elements goes into a list by push and by set
                comb = ", ".join(f"{f}: {self.comb(t[0], f'{x}[0].{f}', f'{y}[{y}.len() - 1].{f}')}" for f, t in fields)
                body.append(f"    if {x}.len() > 0 and {y}.len() > 0 {{\n        {y}.push({name} {{ {comb} }})\n        {x}[{k} % {x}.len()] = {name} {{ {comb} }}\n    }}")
            elif op == 26:
                # map: every element goes through a struct built from its fields
                comb = ", ".join(f"{f}: {self.comb(t[0], f'{x}[i].{f}', f'{x}[0].{f}')}" for f, t in fields)
                body.append(f"    if {x}.len() > 0 and {y}.len() < 10 {{\n        for i in 0..{x}.len() {{\n            {y}.push({name} {{ {comb} }})\n        }}\n    }}")
            elif op == 28:
                body.append(f"    {P} = {x}.enumerate()\n    {Q} = {x}.zip({y})")
            elif op == 29:
                body.append(f"    if {x}.len() > 0 and {P}.len() < 12 {{\n        {P}.push(({k}, {x}[{k} % {x}.len()]))\n        {Q}.push(({self.lit(st)}, {x}[0]))\n        {P}[{k} % {P}.len()] = ({step}, {self.lit(st)})\n    }}")
            elif op == 30:
                body.append(f"    if {P}.len() > 0 {{\n        let g{step} = {P}.remove({k} % {P}.len())\n        {y}.push(g{step}.1)\n        {P}.insert({k} % ({P}.len() + 1), (g{step}.0 + 1, g{step}.1))\n    }}")
            elif op == 31:
                f, t = r.choice(fields)
                body.append(f"    var h{step} = {P}\n    if h{step}.len() > 0 {{\n        h{step}[{k} % h{step}.len()].1.{f} = {t[1](r)}\n        h{step}.reverse()\n        print(\"h \" + showp_{name.lower()}(h{step}))\n    }}\n    if {Q}.len() > 1 {{\n        {Q} = {Q}[1..{Q}.len()] + {Q}[0..1]\n    }}")
            elif op == 32:
                body.append(f"    for (i, e) in {P} {{\n        if i % 2 == {k % 2} and {y}.len() < 14 {{\n            {y}.push(e)\n        }}\n    }}\n    for d in {Q} {{\n        let (u, v) = d\n        if {y}.len() < 14 {{\n            {y}.push(v)\n        }} else {{\n            {y}[0] = u\n        }}\n    }}")
            elif op == 33:
                # an element that one branch keeps, another pushes and a third one does not use
                f = fields[0][0]
                body.append(f"    var m{step}: Opt[{name}] = none\n    var n{step} = {k}\n    for e in {x} {{\n        n{step} += 1\n        if n{step} % 3 == 0 {{\n            m{step} = some(e)\n        }} else if n{step} % 3 == 1 and {y}.len() < 14 {{\n            {y}.push(e)\n        }}\n    }}\n    match m{step} {{\n        some(e) => print(\"m {{e.{f}}}\")\n        none => {{}}\n    }}")
            elif op == 34:
                # a scalar part behind a struct, read alone and added up
                body.append(f"    var t{step} = 0\n    for i in 0..{U}.len() {{\n        t{step} = (t{step} + {U}[i].1) % 1000\n    }}\n    var z{step} = 0.0\n    for i in 0..{V}.len() {{\n        z{step} += {V}[i].2\n    }}\n    print(\"t {{t{step}}} {{z{step}}} {{{W}.len() > 0 and {W}[0].1}}\")")
            elif op == 35:
                body.append(f"    if {U}.len() < 9 {{\n        {U}.push(({self.lit(st)}, {step}))\n        {V}.push(({k}, {self.lit(st)}, {step}.5))\n        {W}.insert({k} % ({W}.len() + 1), ({self.lit(st)}, {r.choice(['true', 'false'])}, {self.lit(st)}))\n    }}")
            elif op == 36:
                # one part of an element of a list that another name shares
                f, t = r.choice(fields)
                body.append(f"    var h{step} = {U}\n    if h{step}.len() > 0 {{\n        h{step}[{k} % h{step}.len()].{r.choice(['1 = ' + str(step), '1 += 3', '0 = ' + self.lit(st), '0.' + f + ' = ' + t[1](r)])}\n        print(\"hu \" + showu_{name.lower()}(h{step}))\n    }}\n    {r.choice([f'{U} = h{step}', 'print(' + chr(34) + 'kept' + chr(34) + ')'])}")
            elif op == 37:
                f, t = r.choice(fields)
                body.append(f"    if {V}.len() > 0 {{\n        {V}[{k} % {V}.len()].{r.choice(['0 = ' + str(step), '2 = 9.25', '2 += 0.5', '1 = ' + self.lit(st), '1.' + f + ' = ' + t[1](r)])}\n    }}")
            elif op == 38:
                f, t = r.choice(fields)
                body.append(f"    if {W}.len() > 0 {{\n        {W}[{k} % {W}.len()].{r.choice(['1 = false', '1 = true', '0 = ' + self.lit(st), '2 = ' + self.lit(st), '0.' + f + ' = ' + t[1](r), '2.' + f + ' = ' + t[1](r)])}\n    }}")
            elif op == 40:
                body.append(f"    if {x}.len() > 0 and {y}.len() > 0 {{\n        print(\"rd \" + read_{n.lower()}({r.randint(0, 3)}, {x}[{k} % {x}.len()], {y}[{y}.len() - 1]))\n    }}")
            elif op == 41:
                body.append(f"    if {x}.len() > 0 {{\n        store_{n.lower()}(mut {y}, {x}[{k} % {x}.len()], {r.randint(0, 2)})\n        store_{n.lower()}(mut {x}, {x}[0], 1)\n    }}")
            elif op == 42:
                body.append(f"    if {x}.len() > 0 {{\n        var s{step} = {x}\n        print(\"sp \" + spoil_{n.lower()}(mut s{step}, s{step}[{k} % s{step}.len()], {r.randint(0, 2)}))\n        {y} = s{step}\n    }}")
            elif op == 43:
                # an element that moves in its list
                body.append(f"    if {x}.len() > 0 {{\n        let e{step} = {x}.remove({k} % {x}.len())\n        {x}.insert({r.randint(0, 7)} % ({x}.len() + 1), e{step})\n    }}")
            elif op == 44:
                body.append(f"    if {x}.len() > 0 {{\n        {x}.insert({k} % ({x}.len() + 1), {x}[{r.randint(0, 7)} % {x}.len()])\n        {y} = {x}\n        if {x}.len() > 9 {{\n            let e{step} = {x}.remove(1)\n            {x} = [e{step}]\n        }}\n    }}")
            elif op >= 46:
                body.append(f"    if {x}.len() > 0 {{\n        print(\"fl \" + fill_{n.lower()}({x}, {r.choice([0, 1, 5, 40, 900, 3000, 9000])}, {r.randint(0, 5)}))\n        print(\"nx \" + next_{n.lower()}({x}, {x}[{k} % {x}.len()], {r.randint(0, 4)}))\n    }}")
            elif op == 45:
                # two elements change places, each time round in a list of its own or a shared one
                body.append(f"    var o{step} = {x}\n    for i in 0..{x}.len() / 2 {{\n        let t = {x}[i]\n        {x}[i] = {x}[{x}.len() - 1 - i]\n        {x}[{x}.len() - 1 - i] = t\n    }}\n    {y} = o{step}")
            elif op == 39:
                # an element taken out of which only the scalar part is used, a slice and a literal of a list
                body.append(f"    if {U}.len() > 1 {{\n        let g{step} = {U}.remove({k} % {U}.len())\n        print(\"g {{g{step}.1}}\")\n    }}\n    if {V}.len() > 2 {{\n        {V} = {V}[1..{V}.len()]\n        {V}.reverse()\n    }}\n    let o{step} = [({self.lit(st)}, {step})]\n    print(\"o {{o{step}[0].1}} {{o{step}[0].0.{fields[-1][0]}}}\")")
            else:
                # the same list read and written at once: a row to a row of one list
                body.append(f"    if {x}.len() > 1 and {x}.len() < 8 {{\n        for i in 0..{x}.len() {{\n            {x}.push({x}[{x}.len() - 1 - i])\n        }}\n    }}\n    if {x}.len() > 1 {{\n        {x}[0] = {x}[{x}.len() - 1]\n        {x}[{x}.len() - 1] = {x}[1]\n    }}")
            if step % 4 == 3 or step == steps - 1:
                for s2 in self.structs:
                    for z in 'abc':
                        body.append(f"    print(\"{s2[0].lower()}{z} \" + show_{s2[0].lower()}({s2[0].lower()}{z}))")
                    for z in 'pquvw':
                        body.append(f"    print(\"{s2[0].lower()}{z} \" + show{z}_{s2[0].lower()}({s2[0].lower()}{z}))")
        return self.decl() + "\nfn main() {\n" + "\n".join(body) + "\n}\n"


def sh(cmd, cwd, timeout=120, env={}):
    try:
        p = subprocess.run(cmd, cwd=cwd, capture_output=True, timeout=timeout, env={**os.environ, **env})
        return p.returncode, p.stdout.decode('utf-8', 'replace').replace('\r\n', '\n'), p.stderr.decode('utf-8', 'replace').replace('\r\n', '\n')
    except subprocess.TimeoutExpired:
        return 'timeout', '', ''


def trap(err):
    ls = [l for l in err.split('\n') if l.startswith('error: ')]
    return ls[-1] if ls else ''


def one(siq, work, seed):
    wd = os.path.join(work, f's{seed}')
    os.makedirs(wd, exist_ok=True)
    src = os.path.join(wd, 'p.sq')
    with open(src, 'w', newline='\n') as f:
        f.write(Gen(seed).program())
    st, out, err = sh([siq, 'run', src, '--no-opt'], wd)
    oracle = (st if st != 0 else 0, out, trap(err))
    if st == 'timeout' or 'error[' in err:
        return seed, 'bad-program', (out + err)[:500], src
    problems = []
    for name, flags in [('flat', ['--flat-lists', '--check-leaks']), ('flat-noopt', ['--flat-lists', '--no-opt', '--check-leaks']), ('scalars', ['--flat-lists=scalars', '--check-leaks', '--verify']), ('plain', ['--no-flat-lists', '--check-leaks']), ('plain-room', ['--no-flat-lists', '--check-leaks'])]:
        exe = os.path.join(wd, name + ('.exe' if IS_WIN else ''))
        b = sh([siq, 'build', src, '-o', exe] + flags, wd, 300, {'SIQ_ROOM': '1'} if name == 'plain-room' else {})
        if b[0] != 0:
            problems.append((name, 'build failed: ' + (b[1] + b[2])[:300]))
            continue
        s2, o2, e2 = sh([exe], wd)
        got = (s2 if s2 != 0 else 0, o2, trap(e2))
        if got[1] != oracle[1] or (got[0] == 0) != (oracle[0] == 0) or got[2] != oracle[2]:
            problems.append((name, f'status {got[0]} vs {oracle[0]}; trap {got[2]!r} vs {oracle[2]!r}; stdout differs: {got[1] != oracle[1]}'))
    if problems:
        keep = os.path.join(work, f'finding-{seed}.sq')
        shutil.copy(src, keep)
        return seed, 'MISMATCH', problems, keep
    shutil.rmtree(wd, ignore_errors=True)
    return seed, 'ok', None, None


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--siq', required=True)
    ap.add_argument('--work', required=True)
    ap.add_argument('--seeds', nargs=2, type=int, default=[1, 100])
    ap.add_argument('--jobs', type=int, default=4)
    a = ap.parse_args()
    os.makedirs(a.work, exist_ok=True)
    first, count = a.seeds
    bad = 0
    with concurrent.futures.ThreadPoolExecutor(a.jobs) as ex:
        for seed, kind, info, path in ex.map(lambda s: one(a.siq, a.work, s), range(first, first + count)):
            if kind != 'ok':
                bad += 1
                print(seed, kind, info, path)
    print(f'{count} programs from seed {first}: {bad} not ok')
    sys.exit(1 if bad else 0)


if __name__ == '__main__':
    main()
