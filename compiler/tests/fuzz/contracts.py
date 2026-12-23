#!/usr/bin/env python3
"""The second pass of the generator (9.64): contracts, effect lists and asserts that hold for the deterministic run of a program.

    python contracts.py --siq PATH --work DIR FIRST [COUNT]      # the annotated programs of seeds FIRST .. FIRST+COUNT-1

The generator (gen.py, blocks.py) makes a program; this pass makes it a program with clauses, so that the prover (`contracts.sq`,
`linarith.sq`), the removal of proved tests and the effect and `!nopanic` checkers see the whole fuzz corpus and not only the
integer functions of `contracts.rs`:

1. *Observe.* Every helper function with plain parameters is wrapped (`f` calls `f__o`, the original), and every top-level
   variable of `p<seed>` is printed at a few places, with marker lines. One run of the interpreter gives the arguments and results
   of every call, what the program printed while each function was running, the functions on the stack when it trapped, and
   the value of each probe.
2. *Annotate (`pos`).* From the observations: `assert x == v` (or a range, `len`, `bits`) at the probe points; `requires` on a helper
   (the exact set of argument tuples seen, or the range of each argument); `ensures` on a helper whose argument tuples are pinned
   by its `requires` (a table of the results seen, a range, a relation to the arguments), so that the clause is true for every input
   the `requires` allows and not only for those that happened; `pub` with the effect list that the run showed (`!stdio` if the
   function printed, or called one that did) and `!nopanic` on functions without contracts. The compiler may refuse any of
   these for a reason that is no bug (the checker cannot prove `!nopanic`, a call with literal arguments in dead code breaks a
   `requires`): such a clause is dropped and the build is tried again. Not droppable: E0518 (the prover disproves a clause that
   held for every input it allows) is a bug of the prover.
3. *Oracles.* The annotated program must print exactly what the plain program printed, on every backend, and with
   `--opt=keep_contracts` (no proved test removed): a difference is a bug of the prover or of the removal of proved tests. Then
   two variants with one thing wrong on purpose: `negE` (a `pub` function that printed, without `!stdio`; a function that was on
   the stack at a trap, with `!nopanic`: the checker must refuse each) and `negC` (an `ensures` and an `assert` that are false in
   the run: the prover must not say `proved`, and the run must stop at them).
"""
import json
import os
import random
import re
import struct
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)

import gen as G  # noqa: E402

PRIM = G.INTS + G.FLOATS + ['Bool', 'Str']
HEAD = re.compile(r'^fn (\w+)\((.*?)\)(?: -> (.+?))? \{$')
MARK = '@@c'
MAX_TUPLES = 8
MAX_CALLS = 4000


def split_top(s):
    """Split on commas outside brackets."""
    out, depth, cur = [], 0, ''
    for ch in s:
        if ch in '([{<|':
            depth += 1 if ch != '|' else 0
        if ch in ')]}>':
            depth -= 1
        if ch == ',' and depth == 0:
            out.append(cur.strip())
            cur = ''
        else:
            cur += ch
    if cur.strip():
        out.append(cur.strip())
    return out


def parse_head(line):
    """(name, [(pname, ptype)], ret) of `fn name(a: T, ..) -> R {`, or None (generic, `mut`, `own`, no plain header)."""
    m = HEAD.match(line)
    if not m or '|' in m.group(2):
        return None
    ps = []
    for p in split_top(m.group(2)):
        mm = re.fullmatch(r'(\w+): (.+)', p)
        if not mm or re.match(r'(mut|own|self)\b', mm.group(2)) or mm.group(1) == 'self':
            return None
        ps.append((mm.group(1), mm.group(2)))
    return m.group(1), ps, m.group(3)


def fn_blocks(lines):
    """[(start, end)] of the functions that begin at column 0 and end with a line `}`."""
    out, i = [], 0
    while i < len(lines):
        if re.match(r'^(pub )?fn \w+', lines[i]):
            j = i + 1
            while j < len(lines) and lines[j] != '}':
                j += 1
            out.append((i, min(j, len(lines) - 1)))
            i = j
        i += 1
    return out


class Fn:
    def __init__(self, name, params, ret, fid):
        self.name, self.params, self.ret, self.id = name, params, ret, fid
        # decoration (filled by decide)
        self.req = None          # text of the requires, without the keyword
        self.ens = []            # the ensures clauses (over `r`)
        self.pinned = False
        self.pub = False
        self.eff = ''            # ` !stdio` or ''
        self.nopanic = False
        self.false_ens = None
        self.binder = 'r'


class Seed:
    def __init__(self, seed, defs, fn, feats, uses):
        self.seed, self.defs, self.fn, self.feats, self.uses = seed, defs, fn, feats, uses
        self.fns = {}            # name -> Fn
        self.probes = {}         # pid -> (var, type)
        self.obs = None
        self.asserts = {}        # pid -> clause text
        self.false_assert = None  # (pid, clause)
        self.active = True       # False: no annotation (instrumentation failed, or dropped for a compile error)
        self.bad = ''
        self.lin = set()         # the helpers of the shape the prover follows (made by lin_helper)
        self.pure_only = set()   # functions that `comptime` calls: no prints in them
        self.probe_at = {}       # line index of p<seed> -> probe ids inserted before it
        self.status, self.trap = 0, ''
        self.idefs, self.ifn = None, None


# ---- step 0: helper functions of the second pass ------------------------------------------------------------------

def start_of(idx, line):
    """Whether a line of p<seed> begins a top-level statement (where a probe or a call may be inserted before it)."""
    return idx > 0 and ((len(line) > 2 and line.startswith('  ') and line[2] not in ' })].') or line == '}')


def decl_of(line):
    """(name, type) of a top-level `let`/`var` with a primitive type that is complete on its line, else None."""
    m = re.match(r'^  (let|var) (\w+): (\w+) = ', line)
    if m and m.group(3) in PRIM and not re.search(r'[{(\[,|+\-*/&<>=]\s*$', line):
        return m.group(2), m.group(3)
    return None


def small(v):
    return f"({v})" if v < 0 else str(v)


def lin_helper(rng, name):
    """A function of `Int` parameters in the shape the prover follows (`+ - *`, `/` and `%` by constants, `abs`, `min`, `max`,
    `clamp`, `if`, `match` on an integer, a `for` over a range, an early `return`); the values stay small, so nothing traps."""
    n = rng.choice([1, 2, 2, 3])
    ps = ['a', 'b', 'c'][:n]
    vs = list(ps)
    lines = []

    def E(d):
        if d <= 0 or rng.random() < 0.25:
            return rng.choice(vs) if rng.random() < 0.7 else small(rng.choice([0, 1, 2, 3, 5, 7, 10, -1, -3]))
        k = rng.choice(['add', 'sub', 'mulc', 'div', 'rem', 'abs', 'min', 'max', 'clamp', 'if', 'mulv', 'neg'])
        a = E(d - 1)
        if k == 'add':
            return f"({a} + {E(d - 1)})"
        if k == 'sub':
            return f"({a} - {E(d - 1)})"
        if k == 'mulc':
            return f"({a} * {small(rng.choice([2, 3, 5, -2]))})"
        if k == 'div':
            return f"({a} / {rng.choice([2, 3, 4, 7, 10])})"
        if k == 'rem':
            return f"({a} % {rng.choice([2, 3, 4, 7, 10])})"
        if k == 'abs':
            return f"({a}).abs()"
        if k == 'min':
            return f"({a}).min({E(d - 1)})"
        if k == 'max':
            return f"({a}).max({E(d - 1)})"
        if k == 'clamp':
            lo = rng.choice([-5, 0, 1, 3])
            return f"({a}).clamp({small(lo)}, {lo + rng.choice([0, 2, 9])})"
        if k == 'if':
            return f"(if {C(d - 1)} {{ {a} }} else {{ {E(d - 1)} }})"
        if k == 'mulv':
            return f"({a} * {E(d - 1)})"
        return f"(0 - {a})"

    def C(d):
        if d <= 0 or rng.random() < 0.6:
            return f"{E(1)} {rng.choice(['==', '!=', '<', '<=', '>', '>='])} {E(1)}"
        k = rng.choice(['and', 'or', 'not'])
        if k == 'not':
            return f"not ({C(d - 1)})"
        return f"({C(d - 1)}) {k} ({C(d - 1)})"

    for _ in range(rng.choice([0, 1, 2])):
        t = f"t{len(vs)}"
        lines.append(f"  let {t} = {E(2)}")
        vs.append(t)
    if rng.random() < 0.3:
        lines.append(f"  var acc = {E(1)}")
        lines.append(f"  for i in 0..{rng.choice([2, 3, 4])} {{")
        vs.append('i')
        lines.append(f"    acc += {E(1)}")
        vs.pop()
        lines.append("  }")
        vs.append('acc')
    if rng.random() < 0.4:
        lines.append(f"  if {C(1)} {{")
        lines.append(f"    return {E(2)}")
        lines.append("  }")
    if rng.random() < 0.25:
        lines += [f"  match {E(1)} {{", f"    0 => {E(2)}", f"    1 | 2 => {E(2)}", f"    3..=9 => {E(2)}", f"    _ => {E(2)}", "  }"]
    else:
        lines.append(f"  {E(3)}")
    head = f"fn {name}(" + ', '.join(f"{p}: Int" for p in ps) + ") -> Int {"
    return chr(10).join([head] + lines + ["}"]), [(p, 'Int') for p in ps]


def extend(sd):
    """Add 2 to 4 helper functions with primitive parameters, made of the generator's guarded expressions, and 2 to 4 calls of
    each (printed) at top-level places of p<seed>: most of the generator's own helpers take lists, structs or closures, which no
    clause can describe."""
    rng = random.Random(sd.seed ^ 0x5E17)
    nums = G.INTS + G.FLOATS
    helpers = []
    smalls = set()
    for k in range(rng.choice([3, 4, 4, 5])):
        if rng.random() < 0.5:
            text, params = lin_helper(rng, f"sy{sd.seed}x{k}")
            sd.defs.append(text)
            helpers.append((f"sy{sd.seed}x{k}", params))
            smalls.add(f"sy{sd.seed}x{k}")
            sd.lin.add(f"sy{sd.seed}x{k}")
            continue
        params = []
        for j in range(rng.choice([1, 2, 2, 3])):
            t = rng.choice(G.INTS + G.INTS + G.FLOATS + ['Bool'] + (['Str'] if rng.random() < 0.15 else []))
            params.append(('abcd'[j], t))
        ret = rng.choice(G.INTS + G.INTS + G.FLOATS + ['Bool', 'Str'])
        g = G.Gen(sd.seed * 1009 + k)
        g.types = sorted({t for _, t in params if t in nums} | {'Int', rng.choice(G.INTS)})
        for n, t in params:
            g.declare(n, t)
        e1 = g.expr_of(ret, rng.choice([2, 3]))
        pre = [f'  print("{{{g.expr_of(rng.choice(params)[1] if rng.random() < 0.5 else "Int", 1)}}}")'] if rng.random() < 0.3 else []
        tail = [f"  {e1}"]
        if rng.random() < 0.5:
            c = g.bexp(2)
            e2 = g.expr_of(ret, 2)
            tail = [f"  if {c} {{", f"    return {e1}", "  }", f"  {e2}"]
        name = f"sy{sd.seed}x{k}"
        head = f"fn {name}(" + ', '.join(f"{n}: {t}" for n, t in params) + f") -> {ret} {{"
        sd.defs.append('\n'.join([head] + g.lines + pre + tail + ["}"]))
        helpers.append((name, params))
    lines = sd.fn.split('\n')
    bounds = [i for i, l in enumerate(lines) if start_of(i, l)]
    if not bounds:
        return
    plan, drv = {}, []
    r2 = random.Random(sd.seed ^ 0x9C0DE)   # its own stream: the programs of the other helpers do not change
    if r2.random() < 0.7:
        # a callee that asks `i < xs.len()` of a `List` and a caller that proves it under guards (9.300): the length of the argument is
        # the length the callee reads, and a wrong binding would remove a test that a call needs (the run with every test kept differs)
        ln = f"ls{sd.seed}"
        sd.defs.append(chr(10).join([f"fn {ln}(xs: List[Int], i: Int) -> Int", "    requires i >= 0 and i < xs.len()", "{", "    xs[i]", "}"]))
        sd.defs.append(chr(10).join([f"fn {ln}d(xs: List[Int], k: Int) -> Int {{", "  var t = 0", "  for i in 0..xs.len() {", f"    t += {ln}(xs, i) % 7", "  }",
                                  "  if k >= 0 and k < xs.len() {", f"    t += {ln}(xs, k)", "  }", "  if xs.len() > 1 {",
                                  f"    t += {ln}(xs, xs.len() - 1) + {ln}(xs, xs.len() - 2)", "  }", "  t", "}"]))
        for _ in range(r2.choice([1, 2, 3])):
            lst = ', '.join(str(r2.randint(-9, 9)) for _ in range(r2.randint(0, 5)))
            plan.setdefault(r2.choice(bounds), []).append((f'  print("{{{ln}d([{lst}], {r2.randint(-2, 6)})}}")', 'raw'))
    for h in helpers:
        pool = [tuple(small(rng.randint(-20, 20)) for _ in h[1]) for _ in range(rng.choice([1, 1, 2, 3]))]
        for _ in range(rng.choice([2, 3, 3, 4])):
            if h[0] in smalls:   # literal arguments only: called from a function with nothing but calls, which the prover follows
                drv.append(f'  print("{{{h[0]}(' + ', '.join(rng.choice(pool)) + ')}")')
            else:
                plan.setdefault(rng.choice(bounds), []).append(h)
    if drv:
        sd.defs.append(chr(10).join([f"fn drv{sd.seed}() {{"] + drv + ["}"]))
        plan.setdefault(rng.choice(bounds), []).append((f"drv{sd.seed}", None))
    if rng.random() < 0.2:
        # a function that traps on its last call, with one that calls it: the stack at the trap holds both, and `!nopanic` on either
        # must be refused (`negE`); the call that traps is the last thing p<seed> does
        kind = rng.choice(['div', 'idx', 'add', 'unwrap'])
        body = {'div': "100 / (a - 7)", 'idx': "[10, 20, 30][a]", 'add': "a + 9223372036854775800", 'unwrap': "(if a < 5 { some(a) } else { none }).unwrap()"}[kind]
        bad = {'div': 7, 'idx': 3, 'add': 100, 'unwrap': 9}[kind]
        nm = f"tr{sd.seed}"
        sd.defs.append(chr(10).join([f"fn {nm}(a: Int) -> Int {{", f"  {body}", "}"]))
        sd.defs.append(chr(10).join([f"fn trc{sd.seed}(a: Int) -> Int {{", f"  {nm}(a) + 1", "}"]))
        plan.setdefault(rng.choice(bounds), []).append((f'  print("{{{nm}(1)}}")', 'raw'))
        plan.setdefault(bounds[-1], []).append((f'  print("{{trc{sd.seed}({bad})}}")', 'raw'))
    lg = G.Gen(sd.seed * 31)
    out, tracked = [], {}
    for idx, line in enumerate(lines):
        for name, params in plan.get(idx, []):
            if params == 'raw':
                out.append(name)
                continue
            if params is None:
                out.append(f"  {name}()")
                continue
            args = []
            for n, t in params:
                vs = sorted(v for v, vt in tracked.items() if vt == t)
                args.append(rng.choice(vs) if vs and rng.random() < 0.5 else lg.lit_of(t))
            out.append(f'  print("{{{name}(' + ', '.join(args) + ')}")')
        out.append(line)
        d = decl_of(line)
        if d:
            tracked[d[0]] = d[1]
    sd.fn = '\n'.join(out)


# ---- step 1: the instrumented program ------------------------------------------------------------------------------

def val_expr(name, t):
    if t == 'Str':
        return f"{{{name}.len()}}"
    if t in G.FLOATS:
        return f"{{{name}.bits()}}"
    return f"{{{name}}}"


def instrument_def(sd, d):
    lines = d.split('\n')
    out, i = [], 0
    blocks = {s: e for s, e in fn_blocks(lines)}
    while i < len(lines):
        h = parse_head(lines[i]) if i in blocks else None
        if not h or h[0] in sd.pure_only:
            out.append(lines[i])
            i += 1
            continue
        name, params, ret = h
        e = blocks[i]
        fid = len(sd.fns) + 1
        sd.fns[name] = Fn(name, params, ret, fid)
        pt = lines[i][len('fn ' + name):lines[i].rindex(' {')]   # `(a: T, ..)` and ` -> R`
        res = 'res__'
        prim = [(n, t) for n, t in params if t in PRIM]
        a = ' '.join(val_expr(n, t) for n, t in prim)
        wpt = pt + (' !stdio' if re.search(r'!\w+', pt) and '!stdio' not in pt and '!io' not in pt else '')
        out.append(f"fn {name}{wpt} {{")
        out.append(f'  print("{MARK}{sd.seed} A {fid} {a}")')
        args = ', '.join(n for n, _ in params)
        if ret:
            out.append(f"  let {res} = {name}__o({args})")
            rv = val_expr(res, ret) if ret in PRIM else ''
            out.append(f'  print("{MARK}{sd.seed} R {fid} {rv}")')
            out.append(f"  {res}")
        else:
            out.append(f"  {name}__o({args})")
            out.append(f'  print("{MARK}{sd.seed} R {fid} ")')
        out.append("}")
        out.append(f"fn {name}__o{pt} {{")
        out.extend(lines[i + 1:e + 1])
        i = e + 1
    return '\n'.join(out)


def instrument_fn(sd, rng):
    lines = sd.fn.split('\n')
    out, tracked, pid = [], {}, 0
    for idx, line in enumerate(lines):
        start = idx > 0 and ((len(line) > 2 and line.startswith('  ') and line[2] not in ' })].') or line == '}')
        if start and tracked and rng.random() < 0.3:
            names = sorted(tracked)
            for v in rng.sample(names, min(len(names), rng.choice([1, 1, 2]))):
                pid += 1
                sd.probes[pid] = (v, tracked[v])
                sd.probe_at.setdefault(idx, []).append(pid)
                out.append(f'  print("{MARK}{sd.seed} P {pid} {val_expr(v, tracked[v])}")')
        out.append(line)
        m = re.match(r'^  (let|var) (\w+): (\w+) = ', line)
        if m and m.group(3) in PRIM and not re.search(r'[{(\[,|+\-*/&<>=]\s*$', line):
            tracked[m.group(2)] = m.group(3)
    return '\n'.join(out)


# ---- step 2: what the run showed ---------------------------------------------------------------------------------

class Obs:
    def __init__(self):
        self.calls = {}          # fid -> [(args raw list, result raw or None (the call did not return))]
        self.probes = {}         # pid -> raw
        self.printed = set()     # fids that were on the stack when the program printed
        self.stack = []          # fids on the stack at the end of the segment (a trap)
        self.base = ''           # the output without the marker lines
        self.n = 0


def parse_obs(seed, text):
    ob = Obs()
    pre = f"{MARK}{seed} "
    stack = []   # [fid, index in calls[fid]]
    base = []
    for line in text.split('\n'):
        if line.startswith(pre):
            parts = line[len(pre):].split(' ')
            kind, fid = parts[0], int(parts[1])
            vals = parts[2:]
            if kind == 'A':
                cs = ob.calls.setdefault(fid, [])
                cs.append((vals, None))
                stack.append((fid, len(cs) - 1))
                ob.n += 1
            elif kind == 'R':
                f, k = stack.pop()
                args = ob.calls[f][k][0]
                ob.calls[f][k] = (args, vals[0] if vals and vals[0] != '' else '')
            elif kind == 'P':
                ob.probes[fid] = vals[0]
        else:
            base.append(line)
            for f, _ in stack:
                ob.printed.add(f)
    ob.stack = [f for f, _ in stack]
    ob.base = '\n'.join(base)
    return ob


def decode(t, raw):
    """(python value, raw) of a logged value of type t."""
    if t == 'Bool':
        return raw == 'true'
    if t in G.INTS or t == 'Str':
        return int(raw)
    bits = int(raw)
    if t == 'Float':
        return struct.unpack('<d', struct.pack('<Q', bits & (2 ** 64 - 1)))[0]
    return struct.unpack('<f', struct.pack('<I', bits & (2 ** 32 - 1)))[0]


# ---- step 3: the clauses -----------------------------------------------------------------------------------------

def num(t, v):
    return G.lit(t, v)


def fnum(v):
    s = repr(float(v)).replace('e+', 'e')
    return f"({s})" if s.startswith('-') else s


def eq_clause(name, t, raw, v):
    """`name == value` for one value of a type (strings by length, floats by bits)."""
    if t in G.INTS:
        return f"{name} == {num(t, v)}"
    if t == 'Bool':
        return name if v else f"not {name}"
    if t == 'Str':
        return f"{name}.len() == {v}"
    return f"{name}.bits() == {G.lit('Int', int(raw))}"


def ne_clause(name, t, raw, v):
    if t in G.INTS:
        return f"{name} != {num(t, v)}"
    if t == 'Bool':
        return f"not {name}" if v else name
    if t == 'Str':
        return f"{name}.len() != {v}"
    return f"{name}.bits() != {G.lit('Int', int(raw))}"


def finite(v):
    return v == v and abs(v) < 1e300


def range_clauses(rng, name, t, vals, both=None):
    """Bounds that hold for all `vals` (python values) of a variable of type t."""
    if not vals:
        return []
    if t in G.INTS:
        lo, hi = min(vals), max(vals)
        cl = []
        if both is True or rng.random() < 0.6:
            cl.append(f"{name} >= {num(t, lo)}")
            cl.append(f"{name} <= {num(t, hi)}")
        else:
            cl.append(f"{name} >= {num(t, lo)}" if rng.random() < 0.5 else f"{name} <= {num(t, hi)}")
        return [' and '.join(cl)]
    if t == 'Str':
        return [f"{name}.len() <= {max(vals)}"] + ([f"{name}.len() >= {min(vals)}"] if rng.random() < 0.4 else [])
    if t == 'Float' and all(finite(v) for v in vals):
        return [f"{name} >= {fnum(min(vals))} and {name} <= {fnum(max(vals))}"]
    if t in G.FLOATS and all(v == v for v in vals):
        return [f"not {name}.is_nan()"]
    return []


def decide(sd, rng):
    """Fill the decoration of each function and the asserts of each probe from the observations."""
    ob = sd.obs
    for f in sd.fns.values():
        calls = ob.calls.get(f.id, [])
        f.binder = 'rv__' if any(n == 'r' for n, _ in f.params) else 'r'
        if not calls or len(calls) > MAX_CALLS:
            continue
        r = f.binder
        prim_idx = [k for k, (_, t) in enumerate(f.params) if t in PRIM]
        # argument tuples (the A lines list the primitive parameters in order)
        tuples, dec = [], []
        for args, res in calls:
            vs = [decode(f.params[k][1], args[j]) for j, k in enumerate(prim_idx)]
            dec.append((vs, args, res))
            tuples.append((tuple(args), res))
        all_prim = len(prim_idx) == len(f.params)
        has_str = any(t == 'Str' for _, t in f.params)
        distinct = sorted({a for a, _ in tuples})
        # results must be a function of the arguments (else there is hidden state: no `ensures`)
        byargs, det = {}, True
        for a, res in tuples:
            if res is not None:
                if byargs.setdefault(a, res) != res:
                    det = False
        pinned = all_prim and not has_str and det and len(distinct) <= MAX_TUPLES and prim_idx and rng.random() < (0.95 if f.name in sd.lin else 0.65)
        # requires
        req = None
        if pinned:
            terms = []
            for a in distinct:
                conj = []
                for j, k in enumerate(prim_idx):
                    n, t = f.params[k]
                    conj.append(eq_clause(n, t, a[j], decode(t, a[j])))
                terms.append('(' + ' and '.join(conj) + ')')
            req = ' or '.join(terms)
            f.pinned = True
        elif prim_idx and rng.random() < 0.8:
            cl = []
            for j, k in enumerate(prim_idx):
                n, t = f.params[k]
                vals = [d[0][j] for d in dec]
                cl.extend(range_clauses(rng, n, t, vals))
            # relations between two parameters of one integer type
            for j1 in range(len(prim_idx)):
                for j2 in range(j1 + 1, len(prim_idx)):
                    n1, t1 = f.params[prim_idx[j1]]
                    n2, t2 = f.params[prim_idx[j2]]
                    if t1 == t2 and t1 in G.INTS and rng.random() < 0.7:
                        if all(d[0][j1] <= d[0][j2] for d in dec):
                            cl.append(f"{n1} <= {n2}")
                        elif all(d[0][j1] >= d[0][j2] for d in dec):
                            cl.append(f"{n1} >= {n2}")
                        elif all(d[0][j1] != d[0][j2] for d in dec) and rng.random() < 0.5:
                            cl.append(f"{n1} != {n2}")
            if cl:
                req = ' and '.join(cl[:4]) if rng.random() < 0.7 else ' and '.join(cl)
        f.req = req
        # ensures (only where the requires pins the domain)
        if pinned and f.ret in PRIM:
            done = [(vs, args, res) for vs, args, res in dec if res is not None]
            if done:
                rt = f.ret
                rres = [(decode(rt, res), res) for _, _, res in done]
                ens = []
                if len(distinct) <= 4 and rng.random() < 0.5 or len(distinct) == 1:
                    rows = []
                    for a in distinct:
                        if a not in byargs:
                            continue
                        res = byargs[a]
                        prem = []
                        for j, k in enumerate(prim_idx):
                            n, t = f.params[k]
                            prem.append(ne_clause(n, t, a[j], decode(t, a[j])))
                        rows.append('(' + ' or '.join(prem + [eq_clause(r, rt, res, decode(rt, res))]) + ')')
                    if rows:
                        ens.append(' and '.join(rows))
                vals = [v for v, _ in rres]
                if rt in G.INTS:
                    ens.extend(range_clauses(rng, r, rt, vals))
                    for j, k in enumerate(prim_idx):
                        n, t = f.params[k]
                        if t == rt:
                            ps = [d[0][j] for d in done]
                            if all(v == p for v, p in zip(vals, ps)) and rng.random() < 0.7:
                                ens.append(f"{r} == {n}")
                            elif all(v >= p for v, p in zip(vals, ps)) and rng.random() < 0.5:
                                ens.append(f"{r} >= {n}")
                            elif all(v <= p for v, p in zip(vals, ps)) and rng.random() < 0.5:
                                ens.append(f"{r} <= {n}")
                            diffs = {v - p for v, p in zip(vals, ps)}
                            if len(diffs) == 1 and rng.random() < 0.7:
                                c = diffs.pop()
                                if -1000 < c < 1000 and c != 0:
                                    ens.append(f"{r} == {n} + {c}" if c > 0 else f"{r} == {n} - {-c}")
                            for j2 in range(j + 1, len(prim_idx)):
                                n2, t2 = f.params[prim_idx[j2]]
                                if t2 == rt:
                                    qs = [d[0][j2] for d in done]
                                    for op, fn_ in (('+', lambda x, y: x + y), ('-', lambda x, y: x - y), ('*', lambda x, y: x * y)):
                                        if rng.random() < 0.5 and all(fn_(p, q) == v for v, p, q in zip(vals, ps, qs)):
                                            ens.append(f"{r} == {n} {op} {n2}")
                                            break
                    if all(v % 2 == 0 for v in vals) and rng.random() < 0.5:
                        ens.append(f"{r} % 2 == 0")
                    elif all(v % 2 == 1 or (v < 0 and v % 2 == 1) for v in vals) and rng.random() < 0.5:
                        ens.append(f"{r} % 2 != 0")
                elif rt == 'Str':
                    ens.extend(range_clauses(rng, r, rt, vals))
                elif rt == 'Float':
                    ens.extend(range_clauses(rng, r, rt, vals))
                elif rt == 'F32':
                    ens.extend(range_clauses(rng, r, rt, vals))
                elif rt == 'Bool':
                    if len(set(vals)) == 1:
                        ens.append(eq_clause(r, rt, '', vals[0]))
                rng.shuffle(ens)
                f.ens = ens[:rng.choice([1, 2, 2, 3])] if ens else []
                v0 = rres[0]
                f.false_ens = ne_clause(r, rt, v0[1], v0[0])
        # effects and !nopanic
        if rng.random() < 0.45:
            f.pub = True
            f.eff = ' !stdio' if f.id in ob.printed else ''
        if rng.random() < 0.4 and not f.req and not f.ens:
            f.nopanic = True
    # asserts at the probe points
    for pid, (v, t) in sd.probes.items():
        raw = ob.probes.get(pid)
        if raw is None:
            continue
        val = decode(t, raw)
        k = rng.random()
        if t in G.INTS:
            if k < 0.35:
                cl = f"{v} == {num(t, val)}"
            else:
                cl = range_clauses(rng, v, t, [val], True)[0]
        elif t == 'Bool':
            cl = eq_clause(v, t, raw, val)
        elif t == 'Str':
            cl = f"{v}.len() == {val}" if k < 0.5 else f"{v}.len() <= {val + 3}"
        elif t == 'Float' and finite(val) and k < 0.5:
            cl = f"{v} >= {fnum(val)} and {v} <= {fnum(val)}"
        elif t in G.FLOATS and val == val and k < 0.7:
            cl = f"not {v}.is_nan()"
        else:
            cl = eq_clause(v, t, raw, val)
        sd.asserts[pid] = cl
    live = [pid for pid in sd.probes if pid in ob.probes]
    if live:
        pid = rng.choice(sorted(live))
        v, t = sd.probes[pid]
        raw = ob.probes[pid]
        sd.false_assert = (pid, ne_clause(v, t, raw, decode(t, raw)))


# ---- rendering ---------------------------------------------------------------------------------------------------

def render_fn_block(f, lines, variant, neg_fns):
    """The lines of one function block with its decoration for the variant."""
    name = f.name
    head = lines[0]
    pt = head[len('fn ' + name):head.rindex(' {')]
    pub, eff, nop, req, ens = '', '', '', None, []
    if variant in ('pos', 'negC', 'negA'):
        req, ens = f.req, list(f.ens)
        if variant == 'negC' and f.false_ens and name in neg_fns:
            ens.append(f.false_ens)
        if variant == 'pos':
            pub = 'pub ' if f.pub else ''
            eff = f.eff if f.pub else ''
            nop = ' !nopanic' if f.nopanic and not req and not ens else ''
    elif variant == 'negE':
        if name in neg_fns:
            kind = neg_fns[name]
            if kind == 'eff':
                pub = 'pub '
            else:
                nop = ' !nopanic'
    if not (pub or eff or nop or req or ens):
        return lines
    h = f"{pub}fn {name}{pt}{eff}{nop}"
    out = [h]
    if req:
        out.append(f"requires {req}")
    if ens:
        out.extend(f"ensures |{f.binder}| {c}" for c in ens)
    out.append('{')
    return out + lines[1:]


def render_def(sd, d, variant, neg_fns, active_fns):
    lines = d.split('\n')
    out, i = [], 0
    blocks = {s: e for s, e in fn_blocks(lines)}
    while i < len(lines):
        h = parse_head(lines[i]) if i in blocks else None
        if h and h[0] in sd.fns and h[0] in active_fns:
            e = blocks[i]
            out.extend(render_fn_block(sd.fns[h[0]], lines[i:e + 1], variant, neg_fns))
            i = e + 1
        else:
            out.append(lines[i])
            i += 1
    return '\n'.join(out)


def render_main(sd, variant, false_assert):
    """The text of p<seed> with the asserts (pos, negC) at the places where the probes were."""
    if variant == 'negE' or not sd.asserts:
        return sd.fn
    out = []
    for idx, line in enumerate(sd.fn.split(chr(10))):
        for pid in sd.probe_at.get(idx, []):
            if variant == 'negA' and false_assert and false_assert[0] == pid:
                out.append(f"  assert {false_assert[1]}")
            elif pid in sd.asserts:
                out.append(f"  assert {sd.asserts[pid]}")
        out.append(line)
    return chr(10).join(out)


# ---- the driver --------------------------------------------------------------------------------------------------

class Pass2:
    """The second pass over the batch of seeds first .. first+count-1."""

    def __init__(self, siq, first, count, wd, build_file, sh, run_segments):
        import blocks
        self.siq, self.first, self.count, self.wd = siq, first, count, wd
        self.build_file, self.sh, self.run_segments = build_file, sh, run_segments
        self.last = first + count - 1
        self.seeds = {}
        self.stats = {}
        self.findings = []       # (seed, kind, detail)
        for s in range(first, first + count):
            defs, fn, feats, uses = blocks.build_program(s)
            self.seeds[s] = Seed(s, list(defs), fn, feats, uses)
            extend(self.seeds[s])
        self.neg_c = {}          # seed -> name of the function that got a false ensures

    def bump(self, k, n=1):
        self.stats[k] = self.stats.get(k, 0) + n

    def find(self, seed, kind, detail):
        self.findings.append((seed, kind, detail))
        self.bump('finding:' + kind)

    # -- text of the whole file for a variant
    def post(self, variant, only=None):
        def f(seed, defs, fn):
            sd = self.seeds.get(seed)
            if not sd or not sd.active or sd.obs is None or variant == 'plain':
                return defs, fn
            neg = self.neg_items(sd, variant)
            act = set(sd.fns)
            nd = [render_def(sd, d, variant, neg, act) for d in sd.defs]
            return nd, render_main(sd, variant, sd.false_assert if variant == 'negA' else None)
        return f

    def neg_items(self, sd, variant):
        if variant == 'negE':
            out = {}
            for f in sd.fns.values():
                if f.id in sd.obs.printed:
                    out[f.name] = 'eff'
            for fid in sd.obs.stack:
                for f in sd.fns.values():
                    if f.id == fid:
                        out[f.name] = 'nopanic'
            return out
        if variant == 'negC':
            return {n: 1 for n, f in sd.fns.items() if f.false_ens and n == self.neg_c.get(sd.seed)}
        return {}

    def text(self, variant):
        return self.build_file(self.first, self.count, False, (), self.post(variant))

    def write(self, name, variant):
        p = os.path.join(self.wd, name)
        with open(p, 'w', encoding='utf-8', newline='\n') as fh:
            fh.write(self.text(variant))
        return p

    def check_json(self, path):
        st, out, err = self.sh([self.siq, 'check', '--json', path], self.wd, 300)
        try:
            data = json.loads(out)
        except ValueError:
            return None
        return data[0] if data else None

    # -- 1. instrument and observe
    def observe(self):
        for s, sd in self.seeds.items():
            rng = random.Random(s ^ 0xC0DE)
            sd.pure_only = set(re.findall(r'\w+', ' '.join(l for d in sd.defs + [sd.fn] for l in d.split(chr(10)) if 'comptime' in l)))
            sd.idefs = [instrument_def(sd, d) for d in sd.defs]
            sd.ifn = instrument_fn(sd, rng)

        def instr(seed, defs, fn):
            sd = self.seeds[seed]
            return (sd.idefs, sd.ifn) if sd.active else (defs, fn)

        def write():
            p = os.path.join(self.wd, 'instr.sq')
            with open(p, 'w', encoding='utf-8', newline='\n') as fh:
                fh.write(self.build_file(self.first, self.count, False, (), instr))
            return p
        p = write()
        st, out, err = self.sh([self.siq, 'check', p], self.wd, 300)
        if st != 0:
            # the programs that do not instrument get no annotation
            for s, sd in self.seeds.items():
                p1 = os.path.join(self.wd, f'instr{s}.sq')
                with open(p1, 'w', encoding='utf-8', newline='\n') as fh:
                    fh.write(self.build_file(s, 1, False, (), instr))
                st1, o1, e1 = self.sh([self.siq, 'check', p1], self.wd, 120)
                if st1 != 0:
                    sd.active = False
                    sd.bad = next((l for l in e1.split('\n') if 'error' in l), e1[:200])
                    self.find(s, 'instrument-error', sd.bad)
            p = write()
        run_from = lambda start: self.sh([self.siq, 'run', p, '--', str(start)], self.wd, 300)
        res = self.run_segments(run_from, self.first, self.last)
        for s, sd in self.seeds.items():
            if not sd.active or s not in res:
                sd.active = False
                continue
            text, status, trap = res[s]
            sd.obs = parse_obs(s, text)
            sd.status, sd.trap = status, trap
        self.bump('instrumented', sum(1 for sd in self.seeds.values() if sd.obs is not None))

    # -- 2. the annotation
    def annotate(self):
        for s, sd in self.seeds.items():
            if sd.obs is None:
                continue
            decide(sd, random.Random(s ^ 0xDEC1DE))
            for f in sd.fns.values():
                if f.req:
                    self.bump('requires')
                if f.ens:
                    self.bump('ensures', len(f.ens))
                if f.pinned:
                    self.bump('pinned-fns')
                if f.pub:
                    self.bump('effect-lists')
                if f.nopanic:
                    self.bump('nopanic')
            self.bump('asserts', len(sd.asserts))

    # -- 3. drop what the compiler refuses for no bug
    def fn_at(self, path_text_lines, line):
        """The name of the function whose block holds `line` (1-based)."""
        best = None
        for i, l in enumerate(path_text_lines):
            m = re.match(r'^(?:pub )?fn (\w+)', l)
            if m:
                if i + 1 <= line:
                    best = m.group(1)
                else:
                    break
        return best

    def settle(self):
        for rnd in range(8):
            p = self.write('pos.sq', 'pos')
            data = self.check_json(p)
            if data is None:
                self.bump('check-unparsable')
                for sd in self.seeds.values():
                    sd.active = False
                return
            errs = [d for d in data['diagnostics'] if d['severity'] == 'error']
            if not errs:
                for c in data.get('contracts', []):
                    self.bump(c['kind'] + ':' + c['status'])
                self.pos_checks()
                return
            lines = open(p, encoding='utf-8').read().split('\n')
            owner = {}
            for sd in self.seeds.values():
                for n in sd.fns:
                    owner[n] = sd
                owner[f"p{sd.seed}"] = sd
            changed = False
            touched = set()
            for d in errs:
                code, line, msg = d['code'], d['at']['line'], d['msg']
                name = self.fn_at(lines, line)
                sd = owner.get(name)
                if name in touched and code != 'E0518':
                    continue
                touched.add(name)
                if code == 'E0518':
                    m = re.search(r'of `(\w+)`', msg)
                    nm = m.group(1) if m else name
                    sd2 = owner.get(nm)
                    if sd2:
                        f = sd2.fns.get(nm)
                        self.find(sd2.seed, 'prover-disproved-true-clause', f"{msg} {d.get('notes')}")
                        if f:
                            f.ens, f.req, f.pinned, changed = [], None, False, True
                    continue
                if code == 'E0435':
                    m = re.search(r'call to `(\w+)`', msg)
                    sd2 = owner.get(m.group(1)) if m else None
                    if sd2:
                        f = sd2.fns[m.group(1)]
                        f.req, f.ens, f.pinned, changed = None, [], False, True
                        self.bump('dropped-requires-dead-call')
                        continue
                if sd is not None and name in sd.fns:
                    f = sd.fns[name]
                    if f.pub or f.nopanic:
                        f.pub, f.nopanic = False, False
                        changed = True
                        self.bump('dropped-decoration:' + code)
                        continue
                    if f.req or f.ens:
                        f.req, f.ens, f.pinned, changed = None, [], False, True
                        self.bump('dropped-contract:' + code)
                        continue
                if sd is not None:
                    # an error in the program itself that the plain program did not have: the annotation is wrong
                    self.find(sd.seed, 'annotation-compile-error', f"{code} {msg} (line {line})")
                    for f in sd.fns.values():
                        f.req, f.ens, f.pub, f.nopanic, f.pinned = None, [], False, False, False
                    sd.asserts = {}
                    sd.false_assert = None
                    changed = True
                else:
                    self.find(self.first, 'annotation-compile-error', f"{code} {msg} (line {line}, no function)")
                    for sd in self.seeds.values():
                        sd.active = False
                    return
            if not changed:
                self.bump('settle-gave-up')
                for sd in self.seeds.values():
                    sd.active = False
                return
        self.bump('settle-gave-up')
        for sd in self.seeds.values():
            sd.active = False

    def pos_checks(self):
        """After the last round: what is left of the clauses (counted), and the `!nopanic` that the checker accepted for a function
        that was on the stack when the program trapped."""
        for s, sd in self.seeds.items():
            if sd.obs is None or not sd.active:
                continue
            self.bump('final-seeds')
            for f in sd.fns.values():
                if f.req:
                    self.bump('final-requires')
                if f.ens:
                    self.bump('final-ensures', len(f.ens))
                if f.pub:
                    self.bump('final-effect-lists')
                if f.nopanic and not f.req and not f.ens:
                    self.bump('final-nopanic')
                    if f.id in sd.obs.stack:
                        self.find(s, 'checker-accepts-nopanic-that-panicked', f"`{f.name}` is accepted as `!nopanic` and the program trapped inside it")
            self.bump('final-asserts', len(sd.asserts))

    # -- 4. the variants with one thing wrong
    def neg_checks(self, rng_seed=0):
        # negE: each `pub` function that printed, without `!stdio`, and each function on the stack at a trap, with `!nopanic`
        want = {}
        for s, sd in self.seeds.items():
            if sd.obs is None or not sd.active:
                continue
            items = self.neg_items(sd, 'negE')
            if items:
                want[s] = items
        if want:
            p = self.write('negE.sq', 'negE')
            data = self.check_json(p)
            lines = open(p, encoding='utf-8').read().split('\n')
            if data is None:
                self.bump('negE-unparsable')
            else:
                refused = set()
                for d in data['diagnostics']:
                    if d['severity'] == 'error':
                        nm = self.fn_at(lines, d['at']['line'])
                        if nm:
                            refused.add(nm)
                for s, items in want.items():
                    for nm, kind in items.items():
                        if nm in refused:
                            self.bump('negE-refused:' + kind)
                        else:
                            self.find(s, 'checker-accepts-' + ('undeclared-effect' if kind == 'eff' else 'nopanic-that-panicked'), f"`{nm}` ({'prints without !stdio' if kind == 'eff' else 'was on the stack at a trap, declared !nopanic'}) is accepted")
        # negC: a false ensures and a false assert
        for s, sd in self.seeds.items():
            if sd.obs is None or not sd.active:
                continue
            cands = sorted(n for n, f in sd.fns.items() if f.false_ens)
            self.neg_c[s] = cands[0] if cands else None
        for rnd in range(6):
            if not any(self.neg_c.get(s) for s in self.seeds):
                return
            p = self.write('negC.sq', 'negC')
            data = self.check_json(p)
            if data is None:
                return
            lines = open(p, encoding='utf-8').read().split('\n')
            errs = [d for d in data['diagnostics'] if d['severity'] == 'error']
            for c in data.get('contracts', []):
                if c['kind'] == 'ensures' and c['status'] == 'proved':
                    for s, sd in self.seeds.items():
                        f = sd.fns.get(c['fn'])
                        if f and self.neg_c.get(s) == c['fn'] and f.false_ens and c['index'] == len(f.ens) + 1:
                            self.find(s, 'prover-proves-false-clause', f"`ensures |{f.binder}| {f.false_ens}` of `{c['fn']}` is proved, and it is false for a call of the run")
                if c['kind'] == 'ensures' and c['status'] != 'proved' and c['index'] == self.false_index(c['fn']):
                    self.bump('negC-status:' + c['status'])
            if not errs:
                break
            owner = {}
            for sd in self.seeds.values():
                for n in sd.fns:
                    owner[n] = sd
            for d in errs:
                msg = d['msg']
                m = re.search(r'of `(\w+)`', msg) if d['code'] == 'E0518' else None
                nm = m.group(1) if m else self.fn_at(lines, d['at']['line'])
                sd = owner.get(nm)
                if d['code'] == 'E0518' and sd and self.neg_c.get(sd.seed) == nm:
                    self.bump('negC-status:disproved')
                    self.neg_c[sd.seed] = None
                elif sd:
                    self.neg_c[sd.seed] = None
                    self.bump('negC-dropped:' + d['code'])
                else:
                    return

    def false_index(self, fn):
        for sd in self.seeds.values():
            f = sd.fns.get(fn)
            if f:
                return len(f.ens) + 1
        return -1

    def neg_run(self, base):
        """Run `negC` (a false `ensures`) and `negA` (a false `assert`): the program must stop at the false clause, and say so."""
        for variant, word, has in (('negC', 'ensures', lambda s, sd: self.neg_c.get(s)), ('negA', 'assertion failed', lambda s, sd: sd.false_assert)):
            if not any(has(s, sd) for s, sd in self.seeds.items() if sd.active and sd.obs is not None):
                continue
            p = self.write(variant + '.sq', variant)
            st, out, err = self.sh([self.siq, 'check', p], self.wd, 300)
            if st != 0:
                self.bump(variant + '-run-skipped')
                continue
            run_from = lambda start, p=p: self.sh([self.siq, 'run', p, '--', str(start)], self.wd, 300)
            res = self.run_segments(run_from, self.first, self.last)
            for s, sd in self.seeds.items():
                if not sd.active or sd.obs is None or s not in res or not has(s, sd):
                    continue
                text, status, trap = res[s]
                self.bump(variant + '-run')
                if word in trap and (trap != sd.trap or text != sd.obs.base):
                    self.bump(variant + '-stopped')
                else:
                    self.find(s, 'false-clause-not-checked', f"{variant}: a program with a false clause did not stop at it (status {status}, trap {trap!r}, function {self.neg_c.get(s)})")

    # -- everything
    def run(self):
        self.observe()
        self.annotate()
        self.settle()
        self.neg_checks()
        self.neg_run(None)
        return self

    def base(self, seed):
        """The output the plain program of the seed has (from the instrumented run), as run_segments gives it."""
        sd = self.seeds[seed]
        if sd.obs is None:
            return None
        return (sd.obs.base, sd.status, sd.trap)


def main(argv):
    import argparse
    import run as R
    import blocks
    ap = argparse.ArgumentParser()
    ap.add_argument('--siq', default=os.environ.get('SIQ', 'siq'))
    ap.add_argument('--work', required=True)
    ap.add_argument('first', type=int)
    ap.add_argument('count', type=int, nargs='?', default=1)
    ap.add_argument('--stats', action='store_true')
    a = ap.parse_args(argv)
    os.makedirs(a.work, exist_ok=True)
    p2 = Pass2(os.path.abspath(a.siq), a.first, a.count, os.path.abspath(a.work), blocks.build_file, R.sh, R.run_segments).run()
    sys.stdout.buffer.write(p2.text('pos').encode('utf-8'))
    if a.stats:
        print(json.dumps(p2.stats, indent=1, sort_keys=True), file=sys.stderr)
        for f in p2.findings:
            print(f, file=sys.stderr)


if __name__ == '__main__':
    main(sys.argv[1:])
