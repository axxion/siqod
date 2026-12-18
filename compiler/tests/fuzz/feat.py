"""Feature blocks of the generator: structs, enums, Opt/Res, closures, strings, collections, generics, tasks, SIMD ...
Each takes a `Prog` (blocks.py), writes statements into its function body (`g.w`) and items into `g.defs`."""
import gen as G


def uid(g, p):
    """A new name for an item (own counter: the names of items must not depend on how many variables were made, for EMI)."""
    g.tn = getattr(g, 'tn', 0) + 1
    return f"{p}{g.seed}x{g.tn}"


def num_types(g):
    return [t for t in g.types if t in G.INTS or t in G.FLOATS]


def from_i(g, t, i, k=None):
    """An expression of type t computed from the Int variable named i (no trap)."""
    k = k if k is not None else g.r.choice([3, 5, 7, 31])
    if t == 'Int' or t == 'I64':
        return f"{i}.wrap_mul({k}).wrap_add({g.r.choice([1, 17, 100])})" if t == 'Int' else f"({i}.wrap_mul({k})).to[I64]()"
    if t in G.INTS:
        lo, hi = G.tmin(t), G.tmax(t)
        m = min(hi, 127)
        return f"(({i} * {k}) & {m}).to[{t}]()"
    if t == 'Float':
        return f"{i}.to[Float]() * {g.pick(['0.5', '1.25', '3.0', '0.1'])} - {g.pick(['1.0', '0.25'])}"
    if t == 'F32':
        return f"{i}.to[F32]() * {g.pick(['0.5', '1.25', '3.0', '0.1'])} - {g.pick(['1.0', '0.25'])}"
    if t == 'Bool':
        return f"{i} % {g.pick([2, 3])} == 0"
    if t == 'Str':
        return f'"s{{{i}}}{g.pick(["é", "x", "日", ""])}"'
    raise ValueError(t)


def update_stmt(g, place, t):
    """A statement that changes the place (a field or element of type t) from its own value."""
    if t in G.FLOATS:
        return g.pick([f"{place} = {place} * {g.pick(['2.0', '0.5', '1.5'])} + {g.pick(['1.0', '0.25'])}", f"{place} += {g.pick(['1.0', '0.5'])}",
                       f"{place} = {place} - {place} * {place}", f"{place} *= {g.pick(['0.5', '3.0'])}"])
    if t in G.INTS:
        return g.pick([f"{place} = {place}.wrap_add({g.pick(['1', '5', '100'])})", f"{place} = {place}.wrap_mul({g.pick(['3', '7'])})",
                       f"{place} = {place} ^ {g.pick(['1', '85', '15'])}", f"{place} = {place}.rotate_left(1)", f"{place} = {place}.wrap_sub({place} >> 1)"])
    if t == 'Str':
        return g.pick([f'{place} += "{g.pick(["x", "é", "日本"])}"', f'{place} = {place} + {place}.len().show()', f'{place} = {place}.upper()'])
    if t == 'Bool':
        return f"{place} = not {place}"
    raise ValueError(t)


def b_struct(g):
    r = g.r
    name = uid(g, 'R')
    nf = r.randrange(2, 6)
    ftypes = [g.pick(num_types(g) + ['Str', 'Bool', 'Int']) for _ in range(nf)]
    names = [f"f{k}" for k in range(nf)]
    decl = f"@derive(Eq, Show, Clone)\nstruct {name} {{\n" + "".join(f"  {n}: {t}\n" for n, t in zip(names, ftypes)) + "}"
    g.defs.append(decl)
    mk = uid(g, 'mk')
    body = ", ".join(f"{n}: {from_i(g, t, 'i')}" for n, t in zip(names, ftypes))
    g.defs.append(f"fn {mk}(i: Int) -> {name} {{\n  {name} {{ {body} }}\n}}")
    # a function with a mut parameter and one with a result
    mutf = uid(g, 'bump')
    k = r.randrange(nf)
    g.defs.append(f"fn {mutf}(mut p: {name}) {{\n  {update_stmt(g, 'p.' + names[k], ftypes[k])}\n}}")
    k2 = r.randrange(nf)
    g.defs.append(f"fn {uid(g, 'pick')}(p: {name}) -> {ftypes[k2]} {{\n  p.{names[k2]}\n}}")
    pickf = g.defs[-1].split('(')[0][3:]
    n = g.pick([2, 3, 5, 9])
    ps = g.fresh('ps')
    g.w(f"var {ps}: List[{name}] = []")
    i = g.fresh('i')
    g.w(f"for {i} in 0..{n} {{")
    g.w(f"  {ps}.push({mk}({i}))")
    g.w("}")
    for _ in range(r.randrange(2, 7)):
        m = g.pick(['setfld', 'setfld', 'setfld2', 'copy', 'mutcall', 'sortby', 'show', 'readfld', 'eq', 'pickf', 'mapfld', 'swap', 'let', 'nested'])
        j = g.fresh('i')
        if m == 'setfld':
            kk = r.randrange(nf)
            g.w(f"for {j} in 0..{ps}.len() {{")
            g.w(f"  {update_stmt(g, f'{ps}[{j}].{names[kk]}', ftypes[kk])}")
            g.w("}")
        elif m == 'setfld2':
            kk, k3 = r.randrange(nf), r.randrange(nf)
            if ftypes[kk] == ftypes[k3] and ftypes[kk] in G.FLOATS + G.INTS:
                op = '+' if ftypes[kk] in G.FLOATS else None
                g.w(f"for {j} in 0..{ps}.len() {{")
                if op:
                    g.w(f"  {ps}[{j}].{names[kk]} = {ps}[{j}].{names[kk]} + {ps}[{j}].{names[k3]} * {ps}[{j}].{names[kk]}")
                else:
                    g.w(f"  {ps}[{j}].{names[kk]} = {ps}[{j}].{names[kk]}.wrap_add({ps}[{j}].{names[k3]})")
                g.w("}")
        elif m == 'copy':
            c = g.fresh('cp')
            g.w(f"let {c} = {ps}")
            kk = r.randrange(nf)
            g.w(f"{update_stmt(g, f'{ps}[0].{names[kk]}', ftypes[kk])}")
            g.w(f'print("{{{c}[0] == {ps}[0]}} {{{c}[0].{names[kk]}}} {{{ps}[0].{names[kk]}}}")')
        elif m == 'mutcall':
            q = g.fresh('q')
            g.w(f"var {q} = {ps}[{r.randrange(n)}]")
            g.w(f"{mutf}(mut {q})")
            g.w(f"{ps}[{r.randrange(n)}] = {q}")
            g.w(f'print("{{{q}.show()}}")')
        elif m == 'sortby':
            kk = r.randrange(nf)
            if ftypes[kk] not in ('Bool',):
                g.w(f"{ps} = {ps}.sort_by(|p| p.{names[kk]})")
        elif m == 'show':
            g.w(f'print("{{{ps}[{r.randrange(n)}].show()}}")')
        elif m == 'readfld':
            kk = r.randrange(nf)
            g.w(f"for {j} in 0..{ps}.len() {{")
            g.w(f'  print("{{{ps}[{j}].{names[kk]}}}")')
            g.w("}")
        elif m == 'eq':
            g.w(f'print("{{{ps}[0] == {ps}[{r.randrange(n)}]}} {{{ps}.len()}}")')
        elif m == 'pickf':
            g.w(f'print("{{{pickf}({ps}[{r.randrange(n)}])}}")')
        elif m == 'mapfld':
            kk = r.randrange(nf)
            g.w(f'print("{{{ps}.map(|p| p.{names[kk]}).show()}}")')
        elif m == 'swap':
            g.w(f"({ps}[0], {ps}[{n - 1}]) = ({ps}[{n - 1}], {ps}[0])")
        elif m == 'let':
            q = g.fresh('q')
            g.w(f"let {q} = {ps}[{r.randrange(n)}]")
            g.w(f"{ps}.push({q})")
            g.w(f"{ps}[{ps}.len() - 1].{names[0]} = {q}.{names[0]}")
            g.w(f'print("{{{q}.show()}}")')
        elif m == 'nested':
            # a struct inside a struct inside a list
            inner = uid(g, 'In')
            outer = uid(g, 'Out')
            ft = g.pick(num_types(g))
            g.defs.append(f"@derive(Eq, Show, Clone)\nstruct {inner} {{\n  a: {ft}\n  b: Int\n}}")
            g.defs.append(f"@derive(Eq, Show, Clone)\nstruct {outer} {{\n  i: {inner}\n  tag: Str\n  v: List[{ft}]\n}}")
            os_ = g.fresh('os')
            g.w(f"var {os_}: List[{outer}] = []")
            g.w(f"for {j} in 0..3 {{")
            g.w(f'  {os_}.push({outer} {{ i: {inner} {{ a: {from_i(g, ft, j)}, b: {j} }}, tag: "t{{{j}}}", v: [{from_i(g, ft, j)}, {from_i(g, ft, j, 3)}] }})')
            g.w("}")
            g.w(f"for {j} in 0..{os_}.len() {{")
            g.w(f"  {update_stmt(g, f'{os_}[{j}].i.a', ft)}")
            g.w(f"  {os_}[{j}].i.b += {j}")
            g.w(f"  {update_stmt(g, f'{os_}[{j}].tag', 'Str')}")
            g.w(f"  {os_}[{j}].v.push({os_}[{j}].i.a)")
            g.w(f"  {update_stmt(g, f'{os_}[{j}].v[0]', ft)}")
            g.w("}")
            g.w(f'print("{{{os_}.show()}}")')
    g.w(f'print("{{{ps}.show()}}")')


def b_enum(g):
    r = g.r
    name = uid(g, 'E')
    t1 = g.pick([t for t in num_types(g)])
    t2 = g.pick([t for t in num_types(g)])
    variants = [f"A({t1})", f"B {{ x: {t2}, y: Str }}", "C", f"D(Int, Int)", f"F(Opt[{t1}])"]
    g.defs.append(f"@derive(Eq, Show, Clone)\nenum {name} {{\n" + "".join(f"  {v}\n" for v in variants) + "}")
    mk = uid(g, 'mk')
    g.defs.append(f"fn {mk}(i: Int) -> {name} {{\n  let m = i % 5\n  if m == 0 {{\n    {name}.A({from_i(g, t1, 'i')})\n  }} else if m == 1 {{\n"
                  f"    {name}.B {{ x: {from_i(g, t2, 'i')}, y: {from_i(g, 'Str', 'i')} }}\n  }} else if m == 2 {{\n    {name}.C\n  }} else if m == 3 {{\n"
                  f"    {name}.D(i, i % 3)\n  }} else {{\n    {name}.F(if i % 2 == 0 {{ some({from_i(g, t1, 'i')}) }} else {{ none }})\n  }}\n}}")
    cmp1 = f"v > {g.lit_of(t1)}" if t1 in G.INTS else f"v > {g.float_lit(t1)}"
    arms = [f"    A(v) if {cmp1} => 1", "    A(v) => 2", f"    B {{ x, y }} if y.len() > 2 => 3", "    B { x: _, y } => y.len() + 10",
            "    C | D(0, _) => 5", "    D(a, b) if a == b => 6", "    D(a, 1) => a * 2", "    D(a, b) => a + b + 100", "    F(some(v)) => 7", "    F(none) => 8"]
    g.defs.append(f"fn {mk}f(e: {name}) -> Int {{\n  match e {{\n" + "\n".join(arms) + "\n  }\n}")
    g.defs.append(f"fn {mk}g(a: {name}, b: {name}) -> Str {{\n  match (a, b) {{\n    ({name}.A(x), {name}.A(y)) => \"aa\"\n    ({name}.C, _) => \"c_\"\n"
                  f"    (_, {name}.C) => \"_c\"\n    ({name}.D(p, _), {name}.D(_, q)) if p > q => \"dd>\"\n    (x, y) if x == y => \"eq\"\n    _ => \"other\"\n  }}\n}}")
    xs = g.fresh('es')
    i = g.fresh('i')
    g.w(f"var {xs}: List[{name}] = []")
    g.w(f"for {i} in 0..{g.pick([5, 7, 10, 13])} {{")
    g.w(f"  {xs}.push({mk}({i}))")
    g.w("}")
    g.w(f"var tot{i} = 0")
    g.w(f"for {i} in 0..{xs}.len() {{")
    g.w(f"  let k = {mk}f({xs}[{i}])")
    g.w(f"  tot{i} += k")
    g.w(f'  print("{{k}} {{{mk}g({xs}[{i}], {xs}[({i} + 1) % {xs}.len()])}}")')
    g.w("}")
    g.w(f'print("{{tot{i}}} {{{xs}.show()}}")')
    g.w(f'print("{{{xs}[0] == {xs}[{xs}.len() - 1]}}")')


def b_optres(g):
    r = g.r
    f = uid(g, 'fo')
    g.defs.append(f"fn {f}(a: Int, b: Int) -> Opt[Int] {{\n  if b == 0 or (a == {-(1 << 63) + 1} - 1 and b == -1) {{\n    return none\n  }}\n  some(a / b)\n}}")
    c = uid(g, 'chain')
    g.defs.append(f"fn {c}(a: Int) -> Opt[Int] {{\n  let x = {f}(a, 3)?\n  let y = {f}(x, 2)?\n  some(x.wrap_add(y))\n}}")
    e = uid(g, 'fr')
    g.defs.append(f"fn {e}(a: Int) -> Res[Int, Str] {{\n  if a < 0 {{\n    return err(\"neg {{a}}\")\n  }}\n  ok(a.wrap_mul(2))\n}}")
    q = uid(g, 'fq')
    g.defs.append(f"fn {q}(a: Int) -> Res[Int, Str] {{\n  let v = {e}(a)?\n  let w = {e}(v.wrap_sub(10))?\n  ok(v.wrap_add(w))\n}}")
    pi = uid(g, 'pi')
    g.defs.append(f"fn {pi}(s: Str) -> Res[Int, Str] {{\n  match s.parse_int() {{\n    some(v) => ok(v)\n    none => err(\"bad: {{s}}\")\n  }}\n}}")
    vals = g.fresh('vs')
    g.w(f"let {vals}: List[Int] = [0, 1, -1, 7, 10, 12, 100, {g.int_lit('Int')}, {g.int_lit('Int')}, {g.int_lit('Int')}]")
    i = g.fresh('i')
    g.w(f"for {i} in 0..{vals}.len() {{")
    g.w(f"  let v = {vals}[{i}]")
    g.w(f'  print("{{{f}(v, 3).show()}} {{{c}(v).show()}} {{{e}(v).show()}} {{{q}(v).show()}}")')
    g.w(f"  print(\"{{{f}(v, 0).unwrap_or(-5)}} {{{c}(v).map(|x| x.wrap_add(1)).unwrap_or(0)}} {{{q}(v).map_err(|m| m.len()).show()}}\")")
    g.w(f"  match {q}(v) {{")
    g.w("    ok(x) => print(\"ok {x}\")")
    g.w("    err(m) => print(\"err {m}\")")
    g.w("  }")
    g.w("}")
    g.w(f'print("{{{pi}("12").show()}} {{{pi}("-3x").show()}} {{{pi}("").show()}} {{{pi}("9223372036854775807").show()}} {{{pi}("9223372036854775808").show()}} {{{pi}(" 5").show()}}")')
    g.w(f'print("{{{c}(100).and_then(|v| {f}(v, 7)).show()}} {{{c}(5).filter(|v| v > 3).show()}} {{{c}(-1).is_none()}}")')


def b_closure(g):
    r = g.r
    t = g.pick([t for t in g.types if t in G.INTS or t in G.FLOATS])
    ap = uid(g, 'app')
    g.defs.append(f"fn {ap}(f: |{t}| -> {t}, x: {t}) -> {t} {{\n  f(f(x))\n}}")
    mkf = uid(g, 'adder')
    op = 'wrap_add' if t in G.INTS else None
    body = f"x.wrap_add(n)" if t in G.INTS else "x + n"
    g.defs.append(f"fn {mkf}(n: {t}) -> |{t}| -> {t} {{\n  |x| {body}\n}}")
    c1 = g.leaf(t, True)
    k = g.fresh('k')
    g.w(f"let {k}: {t} = {g.lit_of(t)}")
    g.w(f"let inc = |x: {t}| {('x.wrap_mul(' + k + ')') if t in G.INTS else ('x * ' + k)}")
    g.w(f'print("{{{ap}(inc, {c1})}}")')
    a = g.fresh('ad')
    g.w(f"let {a} = {mkf}({c1})")
    g.w(f'print("{{{ap}({a}, {k})}} {{{a}({a}({c1}))}}")')
    # captured mutable state in a closure passed directly
    tot = g.fresh('tot')
    ity = g.pick([x for x in g.types if x in G.INTS])
    g.w(f"var {tot}: {ity} = 0")
    n = g.pick([3, 5, 9])
    g.w(f"({n}..{n + 6}).for_each(|x| {tot} = {tot}.wrap_mul(3).wrap_add({from_i(g, ity, 'x')}))")
    g.w(f'print("{{{tot}}}")')
    # a closure stored in a list, called in a loop, and closures capturing values at the time of creation
    fs = g.fresh('fs')
    g.w(f"var {fs}: List[|Int| -> Int] = []")
    i = g.fresh('i')
    g.w(f"for {i} in 0..4 {{")
    g.w(f"  let m = {i} * 3 + 1")
    g.w(f"  {fs}.push(|x| x.wrap_mul(m).wrap_add({i}))")
    g.w("}")
    g.w(f"var acc{i} = 1")
    g.w(f"for f in {fs} {{")
    g.w(f"  acc{i} = f(acc{i})")
    g.w("}")
    g.w(f'print("{{acc{i}}}")')
    # fold/map/filter with closures capturing outer variables
    ks = g.fresh('ks')
    g.w(f"let {ks}: Int = {g.int_lit('Int')} & 255")
    g.w(f'print("{{(0..10).map(|x| x.wrap_mul({ks}).wrap_add(1)).fold(0, |a, x| a.wrap_add(x ^ {ks}))}}")')
    g.w(f'print("{{(1..9).filter(|x| x % 3 != {ks} % 3).map(|x| x * x).show()}}")')


def b_pair(g):
    r = g.r
    t1 = g.pick(num_types(g))
    t2 = g.pick(num_types(g))
    f = uid(g, 'step')
    e1 = f"a.wrap_add(b)" if t1 in G.INTS else "a + b"
    e2 = f"b.wrap_mul({g.pick(['3', '5'])}) ^ a.to[{t2}]()" if False else (f"b.wrap_mul({g.pick(['3', '5'])})" if t2 in G.INTS else f"b * {g.pick(['0.5', '1.5'])} - 1.0")
    g.defs.append(f"fn {f}(a: {t1}, b: {t2}) -> ({t1}, {t2}) {{\n  let na = {'a.wrap_add(1)' if t1 in G.INTS else 'a + 1.0'}\n  (na, {e2.replace('a.to[%s]()' % t2, 'b')})\n}}")
    f3 = uid(g, 'tri')
    g.defs.append(f"fn {f3}(a: Int, b: Float, c: Str) -> (Int, Float, Str) {{\n  (a.wrap_add(1), b * 2.0, c + \"!\")\n}}")
    g.defs.append(f"fn {uid(g, 'opt')}(a: Int) -> (Int, Float) {{\n  (a % 7, a.to[Float]() / 2.0)\n}}")
    fo = g.defs[-1].split('(')[0][3:]
    x, y = g.fresh('px'), g.fresh('py')
    g.w(f"var {x}: {t1} = {g.lit_of(t1)}")
    g.w(f"var {y}: {t2} = {g.lit_of(t2)}")
    i = g.fresh('i')
    g.w(f"for {i} in 0..{g.pick([3, 6, 10])} {{")
    g.w(f"  ({x}, {y}) = {f}({x}, {y})")
    g.w("}")
    g.w(f'print("{{{x}}} {{{y}}}")')
    p = g.fresh('t')
    g.w(f"var {p} = {f3}(1, 2.5, \"a\")")
    g.w(f"for {i} in 0..3 {{")
    g.w(f"  {p} = {f3}({p}.0, {p}.1, {p}.2)")
    g.w("}")
    g.w(f'print("{{{p}.0}} {{{p}.1}} {{{p}.2}} {{{fo}({g.iexp("Int", 1)}.wrap_add(100)).1}}")')
    # a tuple in a list, destructuring
    g.w(f"var tl{i}: List[(Int, Float)] = []")
    g.w(f"for {i} in 0..4 {{")
    g.w(f"  tl{i}.push({fo}({i} * 5))")
    g.w("}")
    g.w(f"for (a, b) in tl{i} {{")
    g.w('  print("{a} {b}")')
    g.w("}")


def b_recur(g):
    r = g.r
    f = uid(g, 'rec')
    depth = g.pick([5, 8, 12])
    g.defs.append(f"fn {f}(n: Int, acc: Int) -> Int {{\n  if n <= 0 {{\n    return acc\n  }}\n  {f}(n - 1, acc.wrap_mul({g.pick([3, 5, 31])}).wrap_add(n))\n}}")
    h = uid(g, 'fib')
    g.defs.append(f"fn {h}(n: Int) -> Int {{\n  if n < 2 {{\n    return n\n  }}\n  {h}(n - 1) + {h}(n - 2)\n}}")
    ev, od = uid(g, 'ev'), uid(g, 'od')
    g.defs.append(f"fn {ev}(n: Int) -> Bool {{\n  if n == 0 {{\n    return true\n  }}\n  {od}(n - 1)\n}}\nfn {od}(n: Int) -> Bool {{\n  if n == 0 {{\n    return false\n  }}\n  {ev}(n - 1)\n}}")
    ff = uid(g, 'frec')
    g.defs.append(f"fn {ff}(x: Float, n: Int) -> Float {{\n  if n == 0 {{\n    return x\n  }}\n  {ff}(x * 1.5 - 0.25, n - 1)\n}}")
    ss = uid(g, 'srec')
    g.defs.append(f"fn {ss}(s: Str, n: Int) -> Str {{\n  if n == 0 {{\n    return s\n  }}\n  {ss}(s + \"{{n}}\", n - 1)\n}}")
    g.w(f'print("{{{f}({depth}, {g.int_lit("Int")})}} {{{h}({depth})}} {{{ev}({depth * 3})}} {{{ff}({g.float_lit("Float")}, {depth})}} {{{ss}("", {depth})}}")')
    ml = uid(g, 'mlist')
    g.defs.append(f"fn {ml}(xs: List[Int], i: Int) -> Int {{\n  if i >= xs.len() {{\n    return 0\n  }}\n  xs[i].wrap_add({ml}(xs, i + 1).wrap_mul(2))\n}}")
    g.w(f'print("{{{ml}([1, 2, 3, {g.int_lit("Int")}, 5], 0)}}")')


def b_str(g):
    r = g.r
    s = g.fresh('st')
    g.w(f"var {s}: Str = {g.str_lit()}")
    i = g.fresh('i')
    for _ in range(r.randrange(3, 8)):
        k = g.pick(['append', 'append', 'interp', 'bytes', 'chars', 'slice', 'find', 'split', 'parse', 'cmp', 'repl', 'loopcat', 'bytescan', 'buf', 'lines', 'trim'])
        if k == 'append':
            g.w(f"for {i} in 0..{g.pick([3, 5, 9])} {{")
            g.w(f"  {s} += {g.pick(['\"x\"', '\"é\"', '\"日\"', '\"{' + i + '}\"', '\"-\"', '\"😀\"'])}")
            g.w(f"  if {s}.len() > 30 {{")
            g.w(f"    {s} = {s}[5..25]")
            g.w("  }")
            g.w("}")
        elif k == 'loopcat':
            g.w(f"var t{i} = \"\"")
            g.w(f"for {i} in 0..{g.pick([4, 8, 20])} {{")
            g.w(f"  t{i} = t{i} + \"{{{i} * 7 % 10}}\"")
            g.w(f"  t{i} += {s}")
            g.w("}")
            g.w(f'print("{{t{i}.len()}} {{t{i}[0..4]}}")')
        elif k == 'interp':
            g.w(f'print("[{{{s}}}] {{{s}.len()}} {{{s}.is_empty()}} {{{s}.upper()}} {{{s}.lower()}}")')
        elif k == 'bytes':
            b = g.fresh('b')
            g.w(f"let {b} = {s}.to_bytes()")
            g.w(f"var h{b}: Int = 0")
            g.w(f"for {i} in 0..{b}.len() {{")
            g.w(f"  h{b} = h{b}.wrap_mul(31).wrap_add({b}[{i}])")
            g.w("}")
            g.w(f'print("{{{b}.len()}} {{h{b}}} {{{b}.text().show()}}")')
        elif k == 'bytescan':
            b = g.fresh('b')
            g.w(f"let {b} = ({s} + \"é日x\").to_bytes()")
            g.w(f"var c{b}: Int = 0")
            g.w(f"for {i} in 0..{b}.len() {{")
            g.w(f"  if {b}[{i}] >= 128 {{")
            g.w(f"    c{b} += 1")
            g.w("  }")
            g.w("}")
            g.w(f'print("{{c{b}}} {{{b}[{b}.len() - 1]}} {{{b}[0..2].len()}}")')
        elif k == 'chars':
            g.w(f'print("{{{s}.chars().len()}} {{{s}.chars().map(|c| c.code()).show()}} {{{s}.rev()}}")')
            g.w(f"for c in {s}.chars() {{")
            g.w(f'  print("{{c}} {{c.is_alpha()}} {{c.upper()}}")')
            g.w("}")
        elif k == 'slice':
            g.w(f"let n{i} = {s}.len()")
            g.w(f"for {i} in 0..=n{i} {{")
            g.w(f'  print("{{{s}[{i}..n{i}]}}|{{{s}[0..{i}]}}")')
            g.w("}")
        elif k == 'find':
            for pat in ['"a"', '"é"', '"日"', '"xx"', '""']:
                g.w(f'print("{{{s}.find({pat}).show()}} {{{s}.contains({pat})}} {{{s}.starts_with({pat})}} {{{s}.ends_with({pat})}}")')
        elif k == 'split':
            g.w(f'print("{{{s}.split({g.pick(["\"a\"", "\" \"", "\"\"", "\",\"", "\"é\""])}).show()}}")')
        elif k == 'parse':
            g.w(f'print("{{{s}.parse_int().show()}} {{{s}.parse_float().show()}} {{{s}.int_or(7)}} {{{s}.float_or(1.5)}}")')
        elif k == 'cmp':
            g.w(f'print("{{{s} < "b"}} {{{s} == {g.str_lit()}}} {{{s} >= {g.str_lit()}}}")')
        elif k == 'repl':
            g.w(f'print("{{{s}.replace({g.pick(["\"a\"", "\"é\"", "\"xx\"", "\" \"", "\"日\""])}, {g.pick(["\"\"", "\"日日\"", "\"é\"", "\"-\""])})}}")')
        elif k == 'lines':
            g.w(f'print("{{({s} + "\\n" + {s} + "\\r\\nz\\n").lines().show()}}")')
        elif k == 'trim':
            g.w(f'print("[{{("  " + {s} + " \\t").trim()}}] [{{({s} + " ").trim_end()}}] [{{(" " + {s}).trim_start()}}]")')
        elif k == 'buf':
            bf = g.fresh('bf')
            g.w(f"var {bf}: Buf[U8] = Buf.new({g.pick([4, 9])})")
            g.w(f"for {i} in 0..{bf}.len() {{")
            g.w(f"  {bf}[{i}] = ({i} * 37 & 255).to[U8]()")
            g.w("}")
            g.w(f"{bf}[1] = {bf}[0].wrap_add({bf}[2])")
            g.w(f'print("{{{bf}.to_bytes().show()}} {{{bf}[1]}}")')
    g.w(f'print("{{{s}}}")')


def b_coll(g):
    r = g.r
    kt = g.pick(['Int', 'Str', 'tuple'])
    m = g.fresh('mp')
    sset = g.fresh('ss')
    kty = {'Int': 'Int', 'Str': 'Str', 'tuple': '(Int, Int)'}[kt]

    def key(i):
        return {'Int': f"({i} * 7 % 11 - 3)", 'Str': f'"k{{{i} % 5}}"', 'tuple': f"({i} % 3, {i} % 2)"}[kt]
    i = g.fresh('i')
    vt = g.pick(['Int', 'Float', 'Str', 'List'])
    vty = {'Int': 'Int', 'Float': 'Float', 'Str': 'Str', 'List': 'List[Int]'}[vt]
    g.w(f"var {m}: Map[{kty}, {vty}] = Map.new()")
    g.w(f"var {sset}: Set[{kty}] = Set.new()")
    g.w(f"for {i} in 0..{g.pick([5, 12, 30])} {{")
    k = key(i)
    if vt == 'Int':
        g.w(f"  {m}[{k}] += {i}")
    elif vt == 'Float':
        g.w(f"  {m}[{k}] += {i}.to[Float]() * 0.5")
    elif vt == 'Str':
        g.w(f"  {m}[{k}] += \"{{{i}}}\"")
    else:
        g.w(f"  {m}[{k}] += [{i}]")
    g.w(f"  {sset}.insert({k})")
    g.w("}")
    g.w(f'print("{{{m}.len()}} {{{m}.keys().show()}} {{{m}.values().show()}}")')
    g.w(f'print("{{{m}.show()}} {{{sset}.show()}} {{{sset}.len()}}")')
    for _ in range(r.randrange(2, 5)):
        c = g.pick(['get', 'remove', 'insert', 'entries', 'contains', 'overwrite', 'setremove', 'iter', 'eq', 'edit'])
        if c == 'get':
            g.w(f'print("{{{m}.get({key(r.randrange(20))}).show()}}")')
        elif c == 'remove':
            g.w(f'print("{{{m}.remove({key(r.randrange(20))}).show()}} {{{m}.len()}}")')
        elif c == 'insert':
            vv = {'Int': '5', 'Float': '2.5', 'Str': '"new"', 'List': '[1, 2]'}[vt]
            g.w(f'print("{{{m}.insert({key(r.randrange(20))}, {vv}).show()}} {{{m}.len()}}")')
        elif c == 'entries':
            g.w(f"for (k, v) in {m}.entries() {{")
            g.w('  print("{k} -> {v}")')
            g.w("}")
        elif c == 'contains':
            g.w(f'print("{{{m}.contains({key(r.randrange(20))})}} {{{sset}.contains({key(r.randrange(20))})}}")')
        elif c == 'overwrite':
            vv = {'Int': '5', 'Float': '2.5', 'Str': '"new"', 'List': '[1, 2]'}[vt]
            g.w(f"{m}[{key(r.randrange(20))}] = {vv}")
        elif c == 'setremove':
            g.w(f'print("{{{sset}.remove({key(r.randrange(20))})}} {{{sset}.insert({key(r.randrange(20))})}} {{{sset}.to_list().show()}}")')
        elif c == 'iter':
            g.w(f"for k in {sset}.to_list() {{")
            g.w('  print("{k}")')
            g.w("}")
        elif c == 'eq':
            g.w(f"let m2{i} = {m}")
            g.w(f"{m}[{key(r.randrange(20))}] = {({'Int': '5', 'Float': '2.5', 'Str': chr(34) + 'new' + chr(34), 'List': '[1, 2]'}[vt])}")
            g.w(f'print("{{m2{i} == {m}}} {{m2{i}.len()}} {{{m}.len()}}")')
        elif c == 'edit' and vt == 'Int':
            g.w(f"{m}.edit({key(r.randrange(20))}, 0, |mut v| v = v.wrap_add(3))")
    # deque and heap
    dq = g.fresh('dq')
    g.w(f"var {dq}: deque.Deque[Int] = deque.Deque.new()")
    g.w(f"for {i} in 0..{g.pick([6, 20, 40])} {{")
    g.w(f"  if {i} % 3 == 0 {{")
    g.w(f"    {dq}.push_front({i})")
    g.w(f"  }} else {{")
    g.w(f"    {dq}.push_back({i} * 2)")
    g.w("  }")
    g.w(f"  if {i} % 5 == 4 {{")
    g.w(f'    print("{{{dq}.pop_front().show()}} {{{dq}.pop_back().show()}}")')
    g.w("  }")
    g.w("}")
    g.w(f'print("{{{dq}}} {{{dq}.len()}} {{{dq}[0]}} {{{dq}.get(100).show()}} {{{dq}.contains(4)}}")')
    hp = g.fresh('hp')
    g.w(f"var {hp}: heap.Heap[(Int, Int)] = heap.Heap.new_min()")
    g.w(f"for {i} in 0..{g.pick([5, 15])} {{")
    g.w(f"  {hp}.push(({i} * 7 % 5, {i}))")
    g.w("}")
    g.w(f'print("{{{hp}.pop().show()}} {{{hp}.peek().show()}} {{{hp}.len()}} {{{hp}.into_sorted().show()}}")')


def b_generic(g):
    r = g.r
    t = g.pick([x for x in g.types if x in G.INTS])
    big = uid(g, 'largest')
    g.defs.append(f"fn {big}[T: Ord](a: T, b: T) -> T {{\n  if a > b {{\n    a\n  }} else {{\n    b\n  }}\n}}")
    gl = uid(g, 'maxl')
    g.defs.append(f"fn {gl}[T: Ord + Clone](xs: List[T]) -> Opt[T] {{\n  if xs.is_empty() {{\n    return none\n  }}\n  var m = xs[0]\n  for x in xs {{\n    if x > m {{\n      m = x\n    }}\n  }}\n  some(m)\n}}")
    tr = uid(g, 'Tr')
    s1, s2 = uid(g, 'Sa'), uid(g, 'Sb')
    g.defs.append(f"trait {tr} {{\n  fn val(self) -> Int\n  fn name(self) -> Str {{\n    \"dflt\"\n  }}\n}}")
    g.defs.append(f"struct {s1} {{\n  a: Int\n}}\nstruct {s2} {{\n  b: Float\n  c: Str\n}}")
    g.defs.append(f"impl {tr} for {s1} {{\n  fn val(self) -> Int {{\n    self.a.wrap_mul(3)\n  }}\n}}\nimpl {tr} for {s2} {{\n  fn val(self) -> Int {{\n    self.c.len() + 1\n  }}\n  fn name(self) -> Str {{\n    \"sb{{self.b}}\"\n  }}\n}}")
    tot = uid(g, 'total')
    g.defs.append(f"fn {tot}[T: {tr}](xs: List[T]) -> Int {{\n  var s = 0\n  for x in xs {{\n    s = s.wrap_add(x.val())\n  }}\n  s\n}}")
    pr = uid(g, 'Pr')
    g.defs.append(f"@derive(Eq, Show, Clone)\nstruct {pr}[A, B] {{\n  a: A\n  b: B\n}}")
    sw = uid(g, 'swap')
    g.defs.append(f"fn {sw}[A, B](p: {pr}[A, B]) -> {pr}[B, A] {{\n  {pr} {{ a: p.b, b: p.a }}\n}}")
    c1, c2 = g.fresh("gq"), g.fresh("gq")
    g.w(f"let {c1}: {t} = {g.lit_of(t)}")
    g.w(f"let {c2}: {t} = {g.lit_of(t)}")
    g.w(f'print("{{{big}({c1}, {c2})}} {{{big}(\\"ab\\", \\"b\\")}} {{{big}({g.float_lit("Float")}, 2.5)}} {{{big}((1, \\"z\\"), (1, \\"a\\"))}}")'.replace('\\"', '"') if False else
        f'print("{{{big}({c1}, {c2})}} {{{big}(c1.to[Int]().show(), c2.to[Int]().show())}}")' if False else f'print("{{{big}({c1}, {c2})}}")')
    g.w(f'print("{{{gl}([{c1}, {c2}, {c1}]).show()}} {{{gl}(([] : List[Int])).show()}}")' if False else f'print("{{{gl}([{c1}, {c2}, {c1}]).show()}}")')
    g.w(f'print("{{{big}("ab", "b")}} {{{big}((1, "z"), (1, "a"))}} {{{big}(2.5, -1.0)}}")')
    g.w(f'print("{{{tot}([{s1} {{ a: 5 }}, {s1} {{ a: {g.int_lit("Int")} & 1023 }}])}} {{{tot}([{s2} {{ b: 1.5, c: "abc" }}])}}")')
    ds = g.fresh('ds')
    g.w(f"var {ds}: List[dyn {tr}] = [{s1} {{ a: 7 }}.to[dyn {tr}](), {s2} {{ b: 0.5, c: \"é\" }}.to[dyn {tr}](), {s1} {{ a: 1 }}.to[dyn {tr}]()]")
    g.w(f"for d in {ds} {{")
    g.w('  print("{d.val()} {d.name()}")')
    g.w("}")
    g.w(f"let p = {pr} {{ a: {c1}, b: \"x\" }}")
    g.w(f'print("{{{sw}(p).show()}} {{p == p}}")')


def b_cow(g):
    r = g.r
    a = g.fresh('a')
    b = g.fresh('b')
    g.w(f"var {a}: List[List[Int]] = [[1, 2], [3], []]")
    g.w(f"let {b} = {a}")
    g.w(f"{a}[0].push(9)")
    g.w(f"{a}[2] = {a}[0]")
    g.w(f"{a}[2].push(10)")
    g.w(f'print("{{{a}.show()}} {{{b}.show()}}")')
    f = uid(g, 'mutl')
    g.defs.append(f"fn {f}(mut xs: List[Int], k: Int) {{\n  xs.push(k)\n  xs[0] = xs[0].wrap_add(k)\n}}")
    f2 = uid(g, 'rd')
    g.defs.append(f"fn {f2}(xs: List[Int], ys: List[Int]) -> Int {{\n  xs.len() * 100 + ys.len()\n}}")
    l = g.fresh('l')
    g.w(f"var {l}: List[Int] = [1, 2, 3]")
    g.w(f"let {l}c = {l}")
    g.w(f"{f}(mut {l}, 5)")
    g.w(f"{f}(mut {l}, 6)")
    g.w(f'print("{{{l}.show()}} {{{l}c.show()}} {{{f2}({l}, {l}c)}} {{{f2}({l}, {l})}}")')
    s = g.fresh('s')
    g.w(f"var {s}: Str = \"abc\"")
    g.w(f"let {s}2 = {s}")
    g.w(f"{s} += \"d\"")
    g.w(f'print("{{{s}}} {{{s}2}}")')
    # nested: struct holding a list, copied and changed
    st = uid(g, 'Hold')
    g.defs.append(f"@derive(Eq, Show, Clone)\nstruct {st} {{\n  v: List[Int]\n  n: Int\n}}")
    h = g.fresh('h')
    g.w(f"var {h} = {st} {{ v: [1, 2], n: 0 }}")
    g.w(f"let {h}2 = {h}")
    g.w(f"{h}.v.push(3)")
    g.w(f"{h}.n += 1")
    g.w(f"var {h}3 = {h}")
    g.w(f"{h}3.v[0] = 100")
    g.w(f'print("{{{h}.show()}} {{{h}2.show()}} {{{h}3.show()}}")')
    # a list of lists modified through a loop with aliasing reads
    m = g.fresh('mm')
    g.w(f"var {m}: List[List[Int]] = []")
    i = g.fresh('i')
    g.w(f"for {i} in 0..4 {{")
    g.w(f"  var row: List[Int] = []")
    g.w(f"  for j in 0..4 {{")
    g.w(f"    row.push({i} * j)")
    g.w("  }")
    g.w(f"  {m}.push(row)")
    g.w("}")
    g.w(f"for {i} in 1..4 {{")
    g.w(f"  for j in 0..4 {{")
    g.w(f"    {m}[{i}][j] = {m}[{i}][j] + {m}[{i} - 1][j]")
    g.w("  }")
    g.w("}")
    g.w(f'print("{{{m}.show()}}")')


def b_float(g):
    """Floating point specials and conversions."""
    r = g.r
    ft = g.pick([t for t in g.types if t in G.FLOATS] or ['Float'])
    if ft not in g.types:
        return
    vals = {'Float': ["0.0", "(-0.0)", "1.0", "(-1.0)", "0.5", "1e308", "5e-324", "2.5", "(-2.5)", "9007199254740993.0", "9223372036854775807.0", "4.5", "3.5", "(-0.5)", "0.1", "1e-320"],
            'F32': ["0.0", "(-0.0)", "1.0", "(-1.0)", "0.5", "3.4028235e38", "1e-45", "2.5", "(-2.5)", "16777217.0", "4.5", "3.5", "(-0.5)", "0.1", "1e-40"]}[ft]
    xs = g.fresh('fv')
    g.w(f"var {xs}: List[{ft}] = [{', '.join(vals)}]")
    nan = f"({ft}.from_bits({0x7FF8000000000000 if ft == 'Float' else 0x7FC00000}))" if False else ("(0.0 / 0.0)" if ft == 'Float' else "F32.from_bits(2143289344)")
    inf = "(1.0 / 0.0)" if ft == 'Float' else "F32.from_bits(2139095040)"
    g.w(f"{xs}.push({nan})")
    g.w(f"{xs}.push({inf})")
    g.w(f"{xs}.push(-{inf})")
    i = g.fresh('i')
    j = g.fresh('j')
    g.w(f"for {i} in 0..{xs}.len() {{")
    g.w(f"  let a = {xs}[{i}]")
    g.w(f'  print("{{a}} {{a.floor()}} {{a.ceil()}} {{a.round()}} {{a.trunc()}} {{a.abs()}} {{-a}} {{a.is_nan()}} {{a.bits()}} {{a.fixed(2)}} {{a.show()}}")')
    g.w(f'  print("{{a < 0.0}} {{a == a}} {{a >= 1.0}} {{a != a}} {{a.min(1.0)}} {{a.max(1.0)}} {{a.sqrt()}}")' if False else f'  print("{{a < 0.0}} {{a == a}} {{a >= 1.0}} {{a != a}} {{a.min(1.0)}} {{a.max(1.0)}}")')
    # to Int conversions only where they fit
    g.w("  if a > -9223372036854775808.0 and a < 9223372036854775808.0 {")
    g.w('    print("{a.to[Int]()} {a.to[Float]().to[Int]()}")' if ft == 'Float' else '    print("{a.to[Int]()}")')
    g.w("  }")
    g.w("  if a >= 0.0 and a < 256.0 {")
    g.w('    print("{a.to[U8]()}")')
    g.w("  }")
    g.w(f"  for {j} in 0..{xs}.len() {{")
    g.w(f"    let b = {xs}[{j}]")
    g.w(f'    print("{{a + b}} {{a - b}} {{a * b}} {{a / b}} {{a < b}} {{a <= b}} {{a == b}} {{a.min(b)}} {{a.max(b)}}")')
    g.w("  }")
    g.w("}")
    g.w(f"var sx = {xs}")
    g.w(f"sx.sort()")
    g.w(f'print("{{sx.show()}} {{{xs}.max().show()}} {{{xs}.min().show()}}")')
    g.w(f"for {i} in 0..4 {{")
    g.w(f"  let q = {i}.to[{ft}]() * 0.1")
    g.w(f'  print("{{q}} {{q.sin()}} {{q.exp()}} {{(q + 1.0).ln()}} {{(q * 5.0).atan()}} {{(q + 0.5).cbrt()}} {{q.powi(3)}} {{q.sqrt()}} {{q.fract()}}")')
    g.w("}")
    g.w(f'print("{{(2.0).powf(0.5)}} {{(-8.0).cbrt()}} {{(1e300).to[{ft}]() * 1e300}} {{(0.1 + 0.2)}} {{({ft}.from_bits(1)).to[Float]()}}")' if False else f'print("{{(0.1).to[{ft}]() + (0.2).to[{ft}]()}} {{(1e10).to[{ft}]().to[Int]()}} {{(16777217).to[{ft}]()}}")')


def b_bits(g):
    r = g.r
    for t in [x for x in g.types if x in G.INTS]:
        a, b = g.fresh('x'), g.fresh('y')
        g.w(f"let {a}: {t} = {g.lit_of(t)}")
        g.w(f"let {b}: {t} = {g.lit_of(t)}")
        g.w(f'print("{{{a}.popcount()}} {{{a}.leading_zeros()}} {{{a}.trailing_zeros()}} {{{a}.byte_swap()}} {{{a}.reverse_bits()}} {{~{a}}} {{{a}.hex()}} {{{a}.bin()}} {{{a}.radix(7)}}")')
        for n in ['0', '1', '-1', '7', '8', '33', '64', '-65', '100']:
            g.w(f'print("{{{a}.rotate_left({n})}} {{{a}.rotate_right({n})}}")')
        w = G.BITS[t]
        for sh in ['0', '1', str(w // 2), str(w - 1)]:
            g.w(f'print("{{{a} << {sh}}} {{{a} >> {sh}}} {{{a} & {b}}} {{{a} | {b}}} {{{a} ^ {b}}}")')
        g.w(f'print("{{{a}.wrap_add({b})}} {{{a}.wrap_sub({b})}} {{{a}.wrap_mul({b})}}")')
        g.w(f"if {b} != 0 {and_not_neg1(t, b)} {{")
        g.w(f'  print("{{{a} / {b}}} {{{a} % {b}}}")')
        g.w("}")
        g.w(f'print("{{{a} < {b}}} {{{a} == {b}}} {{{a}.to[Float]()}} {{{a}.to[F32]()}}")')


def and_not_neg1(t, b):
    return f"and {b} != -1" if G.signed(t) else ""
