"""Calling-convention and loop-shape feature blocks (see feat.py)."""
import gen as G
from feat import uid, from_i, num_types, update_stmt

PTYPES = ['Int', 'Float', 'F32', 'U8', 'I8', 'I16', 'U16', 'I32', 'U32', 'U64', 'Bool', 'Str', 'Char', 'Pair', 'Opt', 'List']


def param_value(g, t, i):
    """An expression of type t from the Int variable i."""
    if t in G.INTS or t in G.FLOATS or t in ('Bool', 'Str'):
        return from_i(g, t, i)
    if t == 'Char':
        return f"Char.from_code(97 + ({i} & 15))"
    if t == 'Pair':
        return f"({i}, {i}.to[Float]() * 0.5)"
    if t == 'Opt':
        return f"(if {i} % 2 == 0 {{ some({i}) }} else {{ none }})"
    if t == 'List':
        return f"[{i}, {i} + 1]"
    raise ValueError(t)


def tname(t):
    return {'Pair': '(Int, Float)', 'Opt': 'Opt[Int]', 'List': 'List[Int]'}.get(t, t)


def upd_expr(g, t, p, q=None):
    """A new value of type t from the parameter p (and q, another parameter of the same type, if there is one)."""
    q = q or p
    if t in G.INTS:
        return g.pick([f"{p}.wrap_add({q})", f"{p}.wrap_mul({q}).wrap_add(1)", f"({p} ^ {q}).rotate_left(1)", f"{p}.wrap_sub({q}) ^ {p}"])
    if t in G.FLOATS:
        return g.pick([f"{p} * {q} + 1.0", f"{p} - {q} * 0.5", f"{p} / (1.0 + {q} * {q})", f"{p}.max({q}) - {p}.min({q})"])
    if t == 'Bool':
        return g.pick([f"{p} != {q}", f"not {p}", f"{p} and {q}"])
    if t == 'Str':
        return g.pick([f'{p} + {q}', f'{p}.upper()', f'{q} + "!"'])
    if t == 'Char':
        return f"{p}.upper()"
    if t == 'Pair':
        return f"({p}.0.wrap_add({q}.0), {p}.1 + {q}.1)"
    if t == 'Opt':
        return f"(if {p}.is_some() {{ {q} }} else {{ some(7) }})"
    if t == 'List':
        return f"{p} + {q}"
    raise ValueError(t)


def b_calls(g):
    r = g.r
    nparam = g.pick([2, 3, 4, 6, 7, 8, 9, 12])
    ts = [g.pick(PTYPES) for _ in range(nparam)]
    nret = min(nparam, g.pick([1, 2, 3, 4, 6]))
    names = [f"a{k}" for k in range(nparam)]
    rs = uid(g, 'Rs')
    fields = [f"r{k}" for k in range(nret)]
    g.defs.append(f"@derive(Eq, Show, Clone)\nstruct {rs} {{\n" + "".join(f"  {f}: {tname(ts[k])}\n" for k, f in enumerate(fields)) + "}")
    f = uid(g, 'call')
    sig = ", ".join(f"{n}: {tname(t)}" for n, t in zip(names, ts))
    body = []
    for k in range(nret):
        same = [j for j in range(nparam) if ts[j] == ts[k] and j != k]
        q = names[g.pick(same)] if same else names[k]
        body.append(f"{fields[k]}: {upd_expr(g, ts[k], names[k], q)}")
    g.defs.append(f"fn {f}({sig}) -> {rs} {{\n  {rs} {{ {', '.join(body)} }}\n}}")
    tf = uid(g, 'tup')
    nt = min(nparam, 3)
    g.defs.append(f"fn {tf}({sig}) -> ({', '.join(tname(ts[k]) for k in range(nt))}) {{\n  ({', '.join(upd_expr(g, ts[k], names[k]) for k in range(nt))})\n}}")
    ii = g.fresh('i')
    g.w(f"for {ii} in 0..{g.pick([2, 3, 5])} {{")
    args = ", ".join(param_value(g, t, f"({ii} + {k})") for k, t in enumerate(ts))
    g.w(f"  let rr = {f}({args})")
    g.w(f'  print("{{rr.show()}}")')
    g.w(f"  let tt = {tf}({args})")
    g.w(f'  print("{{tt.show()}}")')
    g.w("}")
    # a call chain that feeds results back; one with the same function used as a value
    t0 = ts[0]
    if nparam == 1:
        g.w(f"var cur = {param_value(g, t0, '3')}")
        g.w(f"for {ii} in 0..4 {{")
        g.w(f"  cur = {f}(cur).r0")
        g.w("}")
        g.w('print("{cur}")')
    # a recursive function with many mixed arguments
    rf = uid(g, 'mrec')
    g.defs.append(f"fn {rf}(n: Int, a: Float, b: Int, c: U8, d: Float, e: Str, f: Bool, h: I16) -> Float {{\n  if n == 0 {{\n    return a + d + b.to[Float]() + c.to[Float]() + e.len().to[Float]() + h.to[Float]() + (if f {{ 1.0 }} else {{ 0.0 }})\n  }}\n"
                  f"  {rf}(n - 1, d * 0.5, b.wrap_mul(3) % 1000, (c ^ 85), a + 1.0, e + \"x\", not f, (h ^ 255))\n}}")
    g.w(f'print("{{{rf}({g.pick([3, 6, 9])}, 1.5, 7, 200, 0.25, "é", true, -300)}}")')
    # a function taking functions
    hf = uid(g, 'hof')
    g.defs.append(f"fn {hf}(f: |Int, Float| -> Float, g: |Float| -> Int, n: Int) -> Int {{\n  var acc = 0\n  for i in 0..n {{\n    acc = acc.wrap_add(g(f(i, acc.to[Float]() * 0.5)))\n  }}\n  acc\n}}")
    g.w(f'print("{{{hf}(|i, x| x * 0.5 + i.to[Float](), |x| if x > -1e15 and x < 1e15 {{ x.to[Int]() }} else {{ 0 }}, {g.pick([3, 7])})}}")')


def b_loops(g):
    r = g.r
    n = g.pick([4, 5, 8, 9, 16, 17])
    xs = g.fresh('xs')
    t = g.pick(['Int', 'Int', 'Float', 'I32', 'U8', 'U16'])
    if t not in g.types:
        t = 'Int'
    g.w(f"var {xs}: List[{t}] = []")
    i = g.fresh('i')
    g.w(f"for {i} in 0..{n} {{")
    g.w(f"  {xs}.push({from_i(g, t, i)})")
    g.w("}")
    isf = t in G.FLOATS
    for _ in range(r.randrange(2, 6)):
        k = g.pick(['while_next', 'prev', 'rev', 'step', 'guard', 'nested', 'recur', 'minmax', 'swapbubble', 'window', 'last', 'dyn_len'])
        j = g.fresh('i')
        e = (lambda a, b: f"{a} + {b}" if isf else f"{a}.wrap_add({b})")
        if k == 'while_next':
            g.w(f"var {j} = 0")
            g.w(f"while {j} + 1 < {xs}.len() {{")
            g.w(f"  {xs}[{j} + 1] = {e(f'{xs}[{j} + 1]', f'{xs}[{j}]')}")
            g.w(f"  {j} += 1")
            g.w("}")
        elif k == 'prev':
            g.w(f"for {j} in 0..{xs}.len() {{")
            g.w(f"  if {j} > 0 {{")
            g.w(f"    {xs}[{j}] = {e(f'{xs}[{j}]', f'{xs}[{j} - 1]')}")
            g.w("  }")
            g.w("}")
        elif k == 'rev':
            g.w(f"for {j} in 0..{xs}.len() {{")
            g.w(f"  let q = {xs}.len() - 1 - {j}")
            g.w(f"  {xs}[q] = {e(f'{xs}[q]', f'{xs}[{j}]')}")
            g.w("}")
        elif k == 'step':
            s = g.pick([2, 3])
            g.w(f"var {j} = 0")
            g.w(f"while {j} < {xs}.len() {{")
            g.w(f"  {xs}[{j}] = {e(f'{xs}[{j}]', f'{xs}[{j}]')}")
            g.w(f"  {j} += {s}")
            g.w("}")
        elif k == 'guard':
            g.w(f"for {j} in 0..{n + 3} {{")
            g.w(f"  if {j} < {xs}.len() {{")
            g.w(f"    {xs}[{j}] = {e(f'{xs}[{j}]', f'{xs}[{xs}.len() - 1]')}")
            g.w("  }")
            g.w(f"  if {j} >= 2 and {j} - 2 < {xs}.len() {{")
            g.w(f"    {xs}[{j} - 2] = {xs}[{j} - 2]")
            g.w("  }")
            g.w("}")
        elif k == 'nested':
            m = g.fresh('mx')
            rows = g.pick([2, 3, 4])
            g.w(f"var {m}: List[List[{t}]] = []")
            g.w(f"for {j} in 0..{rows} {{")
            g.w(f"  var row: List[{t}] = []")
            g.w(f"  for q in 0..{rows + 1} {{")
            g.w(f"    row.push({xs}[({j} * 3 + q) % {xs}.len()])")
            g.w("  }")
            g.w(f"  {m}.push(row)")
            g.w("}")
            g.w(f"for {j} in 1..{rows} {{")
            g.w(f"  for q in 0..{m}[{j}].len() {{")
            g.w(f"    {m}[{j}][q] = {e(f'{m}[{j}][q]', f'{m}[{j} - 1][q]')}")
            g.w("  }")
            g.w("}")
            g.w(f'print("{{{m}.show()}}")')
        elif k == 'recur':
            a = g.fresh('rc')
            if isf:
                g.w(f"var {a}: Float = {g.pick(['0.5', '1.0', '0.1'])}")
                g.w(f"for {j} in 0..{xs}.len() {{")
                g.w(f"  {a} = {a} * {g.pick(['1.5', '0.9', '3.9'])} * (1.0 - {a}) + {xs}[{j}] * 0.01")
                g.w("}")
            else:
                g.w(f"var {a}: {t} = {g.lit_of(t)}")
                g.w(f"for {j} in 0..{xs}.len() {{")
                g.w(f"  {a} = {a}.wrap_mul({g.pick(['3', '5'])}).wrap_add({xs}[{j}])")
                g.w("}")
            g.w(f'print("{{{a}}}")')
        elif k == 'minmax':
            a = g.fresh('mn')
            g.w(f"var {a} = {xs}[0]")
            g.w(f"for {j} in 1..{xs}.len() {{")
            g.w(f"  if {xs}[{j}] {g.pick(['<', '>'])} {a} {{")
            g.w(f"    {a} = {xs}[{j}]")
            g.w("  }")
            g.w("}")
            g.w(f'print("{{{a}}}")')
        elif k == 'swapbubble':
            g.w(f"for {j} in 0..{xs}.len() {{")
            g.w(f"  for q in 0..{xs}.len() - 1 - {j} {{")
            g.w(f"    if {xs}[q] > {xs}[q + 1] {{")
            g.w(f"      ({xs}[q], {xs}[q + 1]) = ({xs}[q + 1], {xs}[q])")
            g.w("    }")
            g.w("  }")
            g.w("}")
        elif k == 'window':
            g.w(f"for {j} in 0..{xs}.len() - 2 {{")
            g.w(f"  {xs}[{j}] = {e(e(f'{xs}[{j}]', f'{xs}[{j} + 1]'), f'{xs}[{j} + 2]')}")
            g.w("}")
        elif k == 'last':
            g.w(f'print("{{{xs}[{xs}.len() - 1]}} {{{xs}[0]}} {{{xs}.len()}}")')
        elif k == 'dyn_len':
            g.w(f"if {xs}.len() > 2 {{")
            g.w(f"  {xs}.remove(1)")
            g.w(f"}}")
            g.w(f"{xs}.push({xs}[0])")
    g.w(f'print("{{{xs}.show()}}")')
