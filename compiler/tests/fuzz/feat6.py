"""List pipelines (9.322): chains of `map`, `filter` and a consumer over scalar lists. The optimizer fuses a chain into one loop (`opt.sq`, `fuse`);
every backend must still print what the interpreter without the optimizer prints, traps included (the text and the order of what is printed
before it). Closures are arithmetic with captured scalars (the shape that fuses), a few have a call or a division (the shapes that must not)."""
import gen as G
from feat import uid
from feat5 import scoped

INT_STAGES = [
    "x + {k}", "x - {k}", "x * {k}", "x * {k} + {j}", "(x + {k}) * {j}", "x >> 1", "x & {m}", "x | {k}", "x ^ {m}", "-x", "x % {d}", "x / {d}",
    "if x > {k} { x - {j} } else { x + {j} }", "x.wrap_mul({k})", "x.abs()", "{k} / (x - {j})", "(x << 3)", "x * x",
    "4000000000000000000 / (x % 3)", "(x % 3) * 3000000000000000000", "4000000000000000000 / (x % 5 + 1)",
]
INT_TESTS = [
    "x > {k}", "x < {k}", "x % {d} != 0", "x % {d} == {e}", "(x & 1) == 0", "x != {k}", "x >= {k} and x < {j}", "x < {k} or x > {j}", "not (x > {k})",
    "x / {d} > {e}",
]
FLOAT_STAGES = ["v * {fk}", "v + {fk}", "v - {fk}", "v / {fk}", "-v", "v * v", "if v > {fk} { v - 1.0 } else { v + 0.5 }"]
FLOAT_TESTS = ["v > {fk}", "v < {fk}", "v != {fk}", "v * 2.0 > {fk}"]


def fmt(s, fill):
    """`s` with {k}, {j}, ... replaced (the closures hold braces of their own, so `str.format` does not do)."""
    for key, v in fill.items():
        s = s.replace("{" + key + "}", str(v))
    return s


@scoped
def _b_pipe(g):
    r = g.r
    k = r.choice([1, 2, 3, 5, 7, 10, 31, 100, 1000])
    j = r.choice([1, 2, 4, 9, 64, 255])
    m = r.choice([1, 3, 7, 15, 255, 1023])
    d = r.choice([2, 3, 5, 7, 11, 100])
    e = r.choice([0, 1, 2])
    fill = {"k": k, "j": j, "m": m, "d": d, "e": e}
    # the elements: mostly small, now and then one that overflows a stage
    n = r.randrange(0, 40)
    pool = [r.randrange(-50, 400) for _ in range(n)]
    if g.chance(0.12) and n > 0:
        pool[r.randrange(0, n)] = r.choice([9223372036854775807, -9223372036854775807 - 1, 4611686018427387904, 3037000500])
        g.feats.add('trap')
    xs = g.fresh('px')
    lits = ", ".join(G.lit('Int', v) for v in pool)
    g.w(f"let {xs}: List[Int] = [{lits}]")
    cap = g.fresh('pc')
    g.w(f"let {cap} = {k}")
    fill["k"] = cap if g.chance(0.5) else k
    stages = []
    for _ in range(r.randrange(1, 5)):
        if g.chance(0.2):
            # `flat_map` whose closure writes out a list of scalars (a stage of the fused chain, 9.322)
            els = ", ".join(fmt(r.choice(INT_STAGES), fill) for _ in range(r.randrange(1, 4)))
            stages.append(f".flat_map(|x| [{els}])")
        elif g.chance(0.55):
            body = fmt(r.choice(INT_STAGES), fill)
            stages.append(f".map(|x| {body})")
        else:
            body = fmt(r.choice(INT_TESTS), fill)
            stages.append(f".filter(|x| {body})")
    chain = f"{xs}" + "".join(stages)
    sink = r.choice(['sum', 'count', 'fold', 'any', 'all', 'list', 'list', 'sum', 'sum'])
    out = g.fresh('pr')
    if sink == 'sum':
        g.w(f"let {out} = {chain}.sum()")
    elif sink == 'count':
        g.w(f"let {out} = {chain}.count(|x| {fmt(r.choice(INT_TESTS), fill)})")
    elif sink == 'fold':
        g.w(f"let {out} = {chain}.fold({r.choice([0, 1, 7])}, |a, x| {r.choice(['a + x', 'a * 3 + x', 'a ^ x', 'a - x', 'if x > a { x } else { a }'])})")
    elif sink == 'any':
        g.w(f"let {out} = {chain}.any(|x| {fmt(r.choice(INT_TESTS), fill)})")
    elif sink == 'all':
        g.w(f"let {out} = {chain}.all(|x| {fmt(r.choice(INT_TESTS), fill)})")
    else:
        g.w(f"let {out} = {chain}")
    g.w(f'print("pipe {{{out}.show()}}")' if sink == 'list' else f'print("pipe {{{out}}}")')
    if g.chance(0.5):
        # a shared intermediate and a chain in a loop
        mid = g.fresh('pm')
        g.w(f"let {mid} = {xs}.map(|x| x + 1)")
        g.w(f'print("mid {{{mid}.len()}} {{{mid}.filter(|x| x > 3).count(|x| x % 2 == 0)}}")')
        g.w(f"var pt = 0")
        g.w(f"for i in 0..4 {{")
        g.w(f"  pt += {xs}.filter(|x| x > i).map(|x| x % 7).sum()")
        g.w(f"}}")
        g.w('print("loop {pt}")')
    if g.chance(0.5):
        fl = g.fresh('pf')
        vals = ", ".join(r.choice(["0.0", "1.5", "-2.25", "3.0", "0.1", "100.5", "-7.75"]) for _ in range(r.randrange(0, 12)))
        g.w(f"let {fl}: List[Float] = [{vals}]")
        fk = r.choice(["0.5", "1.5", "2.0", "0.1", "3.0"])
        fstages = []
        for _ in range(r.randrange(1, 4)):
            if g.chance(0.6):
                fstages.append(f".map(|v| {fmt(r.choice(FLOAT_STAGES), {'fk': fk})})")
            else:
                fstages.append(f".filter(|v| {fmt(r.choice(FLOAT_TESTS), {'fk': fk})})")
        fch = fl + "".join(fstages)
        fs = r.choice(['sum', 'count', 'any', 'list'])
        if fs == 'sum':
            g.w(f'print("fsum {{{fch}.sum().bits()}}")')
        elif fs == 'count':
            g.w(f'print("fcount {{{fch}.count(|v| v > {fk})}}")')
        elif fs == 'any':
            g.w(f'print("fany {{{fch}.any(|v| v > {fk})}}")')
        else:
            g.w(f'print("flist {{{fch}.show()}}")')


b_pipe = _b_pipe


@scoped
def _b_unroll(g):
    """Loops of a constant few passes (9.324: `opt.sq`, `unroll`) and lists of constant length that they read and change (`list_sroa`):
    the optimizer writes them out; every check, every print and every trap must come in the same order as in the loop."""
    r = g.r
    n = r.randrange(1, 10)
    lo = r.randrange(-2, 3)
    step = r.choice([1, 1, 1, 2, 3])
    k = r.choice([1, 2, 3, 5, 7, 1000, 3037000500])
    c = r.randrange(0, 20)
    acc = g.fresh('ua')
    g.w(f"var {acc} = {r.choice([0, 1, 7, -3])}")
    shown = g.chance(0.4)
    form = r.choice(['for', 'while', 'down', 'tri', 'nest', 'brk', 'cont', 'list', 'listset', 'lists'])
    body = f"{acc} = {acc} * {k} + IDX + {c}"
    if form == 'for':
        if step == 1:
            g.w(f"for i in {lo}..{lo + n} {{" if g.chance(0.5) else f"for i in {lo}..={lo + n - 1} {{")
        else:
            g.w(f"for q in 0..{n} {{")
            g.w(f"  let i = {lo} + q * {step}")
        g.w("  " + body.replace("IDX", "i"))
        if shown:
            g.w(f'  print("u {{i}} {{{acc}}}")')
        g.w("}")
    elif form == 'while':
        i = g.fresh('ui')
        g.w(f"var {i} = {lo}")
        g.w(f"while {i} < {lo + n * step} {{")
        g.w("  " + body.replace("IDX", i))
        if shown:
            g.w(f'  print("u {{{i}}} {{{acc}}}")')
        g.w(f"  {i} += {step}")
        g.w("}")
    elif form == 'down':
        i = g.fresh('ui')
        g.w(f"var {i} = {lo + n * step}")
        g.w(f"while {i} > {lo} {{")
        g.w("  " + body.replace("IDX", i))
        if shown:
            g.w(f'  print("u {{{i}}} {{{acc}}}")')
        g.w(f"  {i} -= {step}")
        g.w("}")
    elif form == 'tri':
        g.w(f"for i in 0..{n} {{")
        g.w(f"  for j in (i + 1)..{n} {{")
        g.w(f"    {acc} = {acc} * {k} + i * j + {c}")
        if shown:
            g.w(f'    print("u {{i}} {{j}} {{{acc}}}")')
        g.w("  }")
        g.w("}")
    elif form == 'nest':
        m = r.randrange(1, 4)
        g.w(f"for i in 0..{n} {{")
        g.w(f"  for j in 0..{m} {{")
        g.w(f"    {acc} = {acc} * {k} + i - j + {c}")
        g.w("  }")
        if shown:
            g.w(f'  print("u {{i}} {{{acc}}}")')
        g.w("}")
    elif form == 'brk':
        g.w(f"for i in 0..{n} {{")
        g.w(f"  if {acc} > {r.choice([5, 50, 5000])} {{")
        g.w("    break")
        g.w("  }")
        g.w("  " + body.replace("IDX", "i"))
        g.w("}")
    elif form == 'cont':
        g.w(f"for i in 0..{n} {{")
        g.w(f"  if i % {r.choice([2, 3])} == 0 {{")
        g.w("    continue")
        g.w("  }")
        g.w("  " + body.replace("IDX", "i"))
        if shown:
            g.w(f'  print("u {{i}} {{{acc}}}")')
        g.w("}")
    else:
        ln = r.randrange(1, 7)
        xs = g.fresh('ux')
        vals = ", ".join(str(r.randrange(-9, 30)) for _ in range(ln))
        g.w(f"var {xs}: List[Int] = [{vals}]")
        # the loop may run past the end of the list: the trap must come at the same pass
        top = n if g.chance(0.3) else min(n, ln)
        if form == 'list':
            g.w(f"for i in 0..{top} {{")
            g.w(f"  {acc} = {acc} * {k} + {xs}[i] + {c}")
            g.w("}")
        elif form == 'listset':
            g.w(f"for i in 0..{top} {{")
            g.w(f"  {xs}[i] = {xs}[i] * {k} + {c}")
            g.w(f"  {acc} += {xs}[i]")
            g.w("}")
        else:
            # pairs, as the n-body kernel: a loop round a loop over a list that is carried
            g.w(f"for _s in 0..{r.randrange(1, 4)} {{")
            g.w(f"  for i in 0..{min(ln, 4)} {{")
            g.w(f"    for j in (i + 1)..{min(ln, 4)} {{")
            g.w(f"      let d = {xs}[i] - {xs}[j]")
            g.w(f"      {xs}[i] = {xs}[i] - d / 3")
            g.w(f"      {xs}[j] = {xs}[j] + d / 3")
            g.w("    }")
            g.w("  }")
            g.w("}")
        g.w(f'print("ulist {{{xs}.show()}}")')
    g.w(f'print("unroll {{{acc}}}")')


b_unroll = _b_unroll

