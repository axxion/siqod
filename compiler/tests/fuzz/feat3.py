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


def _opaque_pair(g, n):
    """Two indices into a list of length n that the compiler cannot know: sometimes equal, sometimes not."""
    ln = g.fresh('ln')
    # An unknown number that is the same on every run: the length of the argument is the number of digits of the seed the run
    # started at, and a run that starts later (after a program that traps, or one that a back end leaves out) would print another
    # index (9.420: the "difference" of seed 17 on wasm). An opaque zero and a constant of the generator's own.
    g.w(f"let {ln}: Int = arg(0).len() - arg(0).len() + {g.pick(list(range(2 * n)))}")
    i, j = g.fresh('ai'), g.fresh('aj')
    g.w(f"let {i}: Int = {ln} % {n}")
    d = g.pick([0, 0, n, 1, 2, n - 1, 2 * n])
    g.w(f"let {j}: Int = ({ln} + {d}) % {n}")
    return i, j


def _b_alias(g):
    """Stores through computed places that may or may not be the place that is read next (CSE, store forwarding and bounds proofs must not assume)."""
    r = g.r
    n = g.pick([2, 3, 5, 8])
    t = g.pick(num_types(g))
    isf = t in G.FLOATS
    i, j = _opaque_pair(g, n)
    A, B, C = g.lit_of(t), g.lit_of(t), g.lit_of(t)
    form = g.pick(['list', 'list', 'struct', 'grid', 'buf', 'array', 'selfop', 'tuple', 'loop', 'bytes', 'cow', 'strself', 'fields'])
    xs = g.fresh('al')
    if form == 'list':
        g.w(f"var {xs}: List[{t}] = [{', '.join(g.lit_of(t) for _ in range(n))}]")
        g.w(f"{xs}[{i}] = {A}")
        g.w(f"let a = {xs}[{i}]")
        g.w(f"{xs}[{j}] = {B}")
        g.w(f"let b = {xs}[{i}]")
        g.w(f"let c = {xs}[{j}]")
        g.w(f"{xs}[{i}] = {xs}[{j}]")
        g.w(f"{xs}[{j}] = {C}")
        g.w(f'print("{{a}} {{b}} {{c}} {{{xs}[{i}]}} {{{xs}.show()}}")')
    elif form == 'struct':
        st = uid(g, 'Al')
        g.defs.append(f"@derive(Eq, Show, Clone)\nstruct {st} {{\n  x: {t}\n  y: {t}\n  n: Int\n}}")
        g.w(f"var {xs}: List[{st}] = []")
        g.w(f"for q in 0..{n} {{")
        g.w(f"  {xs}.push({st} {{ x: {A}, y: {B}, n: q }})")
        g.w("}")
        g.w(f"{xs}[{i}].x = {C}")
        g.w(f"let a = {xs}[{i}].x")
        g.w(f"{xs}[{j}].x = {A}")
        g.w(f"let b = {xs}[{i}].x")
        g.w(f"{xs}[{j}].n += 1")
        g.w(f"let c = {xs}[{i}].n")
        g.w(f"let keep = {xs}[{i}]")
        g.w(f"{xs}[{j}].y = {C}")
        g.w(f'print("{{a}} {{b}} {{c}} {{keep.show()}} {{{xs}[{i}].show()}}")')
    elif form == 'grid':
        g.w(f"var {xs}: List[List[{t}]] = []")
        g.w(f"for q in 0..{n} {{")
        g.w(f"  {xs}.push([{A}, {B}, {C}])")
        g.w("}")
        g.w(f"{xs}[0] = {xs}[{j}]")
        g.w(f"{xs}[{i}][1] = {B}")
        g.w(f"let a = {xs}[{j}][1]")
        g.w(f"{xs}[0][2] = {A}")
        g.w(f"let b = {xs}[{i}][2]")
        g.w(f'print("{{a}} {{b}} {{{xs}.show()}}")')
    elif form == 'buf' and t not in ('Str',):
        bt = g.pick(['U8', 'I16', 'U32', 'F32', 'Float']) if True else t
        bl = G.lit  # literals of the buffer's type
        la, lb = (g.float_lit(bt), g.float_lit(bt)) if bt in G.FLOATS else (g.int_lit(bt), g.int_lit(bt))
        g.w(f"var {xs}: Buf[{bt}] = Buf.new({n})")
        g.w(f"{xs}[{i}] = {la}")
        g.w(f"let a = {xs}[{i}]")
        g.w(f"{xs}[{j}] = {lb}")
        g.w(f"let b = {xs}[{i}]")
        g.w(f'print("{{a}} {{b}} {{{xs}.to_bytes().show()}}")')
    elif form == 'bytes':
        g.w(f"var {xs}: Buf[U8] = Buf.new({n})")
        g.w(f"{xs}[{i}] = 7")
        g.w(f"let bs = {xs}.to_bytes()")
        g.w(f"{xs}[{j}] = 9")
        g.w(f'print("{{bs.show()}} {{{xs}.to_bytes().show()}} {{bs[{i}]}} {{{xs}[{i}]}}")')
    elif form == 'array':
        g.w(f"var {xs}: Array[{t}, {n}] = Array.fill({A})")
        g.w(f"{xs}[{i}] = {B}")
        g.w(f"let cp = {xs}")
        g.w(f"{xs}[{j}] = {C}")
        g.w(f'print("{{{xs}.to_list().show()}} {{cp.to_list().show()}} {{{xs}[{i}]}}")')
    elif form == 'selfop':
        g.w(f"var {xs}: List[{t}] = [{', '.join(g.lit_of(t) for _ in range(n))}]")
        k = g.pick(['+', 'ins', 'push', 'rem', 'cat'])
        if k == '+':
            g.w(f"{xs} = {xs} + {xs}")
        elif k == 'ins':
            g.w(f"{xs}.insert({i}, {xs}[{j}])")
        elif k == 'push':
            g.w(f"{xs}.push({xs}[{xs}.len() - 1])")
            g.w(f"{xs}.push({xs}[{i}])")
        elif k == 'rem':
            g.w(f"let gone = {xs}.remove({i})")
            g.w(f"{xs}.push(gone)")
        else:
            g.w(f"{xs} = {xs}[0..{n // 2 + 1}] + {xs}[{n // 2}..{n}] + {xs}")
        g.w(f'print("{{{xs}.show()}} {{{xs}.len()}}")')
    elif form == 'tuple':
        g.w(f"var {xs}: List[{t}] = [{', '.join(g.lit_of(t) for _ in range(n))}]")
        g.w(f"({xs}[{i}], {xs}[{j}]) = ({xs}[{j}], {xs}[{i}])")
        g.w(f'print("{{{xs}.show()}}")')
        if isf:
            g.w(f"({xs}[{i}], {xs}[{j}]) = ({xs}[{j}] + 1.0, {xs}[{i}] * 2.0)")
            g.w(f"{xs}[{i}] += {xs}[{j}]")
        else:
            g.w(f"({xs}[{i}], {xs}[{j}]) = ({xs}[{j}].wrap_add(1), {xs}[{i}].wrap_mul(2))")
            g.w(f"{xs}[{i}] = {xs}[{i}] ^ {xs}[{j}]")
        g.w(f'print("{{{xs}.show()}}")')
    elif form == 'loop':
        g.w(f"var {xs}: List[{t}] = [{', '.join(g.from_i_lit(t, q) if False else g.lit_of(t) for q in range(n))}]")
        k1, k2 = g.pick([1, 2, 3, 5]), g.pick([0, 1, 2, 4])
        g.w(f"for q in 0..{n * 2} {{")
        e = f"{xs}[(q * {k1} + {k2}) % {n}]"
        w_ = f"{xs}[(q * {k2 + 1}) % {n}]"
        if isf:
            g.w(f"  {w_} = {e} * 0.5 + {w_}")
        else:
            g.w(f"  {w_} = {e}.wrap_add({w_}.rotate_left(1))")
        g.w("}")
        g.w(f'print("{{{xs}.show()}}")')
    elif form == 'cow':
        g.w(f"var {xs}: List[{t}] = [{', '.join(g.lit_of(t) for _ in range(n))}]")
        g.w(f"let first = {xs}")
        g.w(f"var second = {xs}")
        g.w(f"{xs}[{i}] = {A}")
        g.w(f"second[{j}] = {B}")
        g.w(f"let third = second")
        g.w(f"second[{i}] = {C}")
        g.w(f'print("{{first.show()}} {{{xs}.show()}} {{second.show()}} {{third.show()}}")')
    elif form == 'strself':
        g.w(f"var {xs}: Str = {g.str_lit()}")
        g.w(f"let before = {xs}")
        g.w(f"{xs} += {xs}")
        g.w(f"{xs} = {xs} + {xs}[0..{xs}.len() / 2]")
        g.w(f"{xs} += \"{{{xs}.len()}}\"")
        g.w(f"if {xs}.len() > 50 {{")
        g.w(f"  {xs} = {xs}[0..50]")
        g.w("}")
        g.w(f'print("{{before}} {{{xs}}}")')
    else:
        # two fields of one struct changed through a copy and through the original
        st = uid(g, 'Fl')
        g.defs.append(f"@derive(Eq, Show, Clone)\nstruct {st} {{\n  a: {t}\n  b: {t}\n  s: Str\n}}")
        g.w(f"var {xs} = {st} {{ a: {A}, b: {B}, s: \"x\" }}")
        g.w(f"var other = {xs}")
        g.w(f"{xs}.a = {xs}.b")
        g.w(f"other.s += {xs}.s")
        g.w(f"{xs}.s += \"y\"")
        g.w(f"let snap = {xs}")
        g.w(f"{xs}.b = {C}")
        g.w(f'print("{{{xs}.show()}} {{other.show()}} {{snap.show()}}")')


def b_alias(g):
    g.w("if true {")
    g.push_scope()
    g.ind += 1
    _b_alias(g)
    g.ind -= 1
    g.pop_scope()
    g.w("}")
