"""More feature blocks: ownership (`own`, `mut`), iteration shapes, enums with ordering, structs of mixed field widths (see feat.py)."""
import gen as G
from feat import uid, from_i, num_types, update_stmt


def scoped(fn):
    """A block wrapped in `if true { }` of its own, so that its names cannot clash with the names of another block."""
    def wrapper(g):
        g.w("if true {")
        g.push_scope()
        g.ind += 1
        fn(g)
        g.ind -= 1
        g.pop_scope()
        g.w("}")
    wrapper.__name__ = fn.__name__.lstrip('_')
    return wrapper


@scoped
def _b_own(g):
    """`own` and `mut` parameters, closures that own or change their argument, in-place updates of map values."""
    r = g.r
    t = g.pick([x for x in g.types if x in G.INTS or x in G.FLOATS])
    isf = t in G.FLOATS
    f1, f2, f3 = uid(g, 'own'), uid(g, 'mutf'), uid(g, 'both')
    add = "x + 1.0" if isf else "x.wrap_add(1)"
    g.defs.append(f"fn {f1}(own xs: List[{t}], k: {t}) -> List[{t}] {{\n  xs.push(k)\n  xs.push(xs[0])\n  xs\n}}")
    g.defs.append(f"fn {f2}(mut xs: List[{t}], mut n: Int, k: {t}) {{\n  xs.push(k)\n  n += xs.len()\n  xs[0] = k\n}}")
    g.defs.append(f"fn {f3}(own s: Str, mut t: Str) -> Str {{\n  t += s\n  s + t\n}}")
    xs = g.fresh('ow')
    g.w(f"var {xs}: List[{t}] = [{g.lit_of(t)}, {g.lit_of(t)}, {g.lit_of(t)}]")
    g.w(f"let keep = {xs}")
    g.w(f"{xs} = {f1}(own {xs}, {g.lit_of(t)})")
    g.w(f'print("{{{xs}.show()}} {{keep.show()}}")')
    g.w("var cnt = 5")
    g.w(f"{f2}(mut {xs}, mut cnt, {g.lit_of(t)})")
    g.w(f'print("{{{xs}.show()}} {{cnt}}")')
    g.w(f'var st = "ab"')
    g.w(f'let r1 = {f3}(own "é日", mut st)')
    g.w('print("{r1} {st}")')
    g.w(f"let ys = {xs}.map_owned(|own v| v)")
    g.w(f"let total = [1, 2, 3, 4].fold_owned([0], |own acc, x| {{ acc.push(acc[acc.len() - 1] + x)\n acc }})")
    g.w('print("{ys.len()} {total.show()}")')
    g.w(f"var m: Map[Int, List[{t}]] = Map.new()")
    g.w("for q in 0..6 {")
    g.w(f"  m.edit(q % 3, [], |mut v| v.push({g.lit_of(t)}))")
    g.w(f"  m.update_owned(q % 2, [], |own v| {{ v.push({g.lit_of(t)})\n v }})")
    g.w("}")
    g.w('print("{m.show()}")')
    g.w("let o: Opt[Int] = if cnt > 3 { some(cnt) } else { none }")
    g.w("let o2 = o.map(|n| n * 2).show()")
    g.w('print("{o.map_owned(|own n| n + 1).show()} {o2}")')
    g.w("let sh = Shared.new([1, 2])")
    g.w("sh.lock(|mut v| v.push(3))")
    g.w("sh.update_owned(|own v| { v.push(4)\n v })")
    g.w('print("{sh.get().show()}")')


b_own = _b_own


@scoped
def _b_iter(g):
    """Loops over enumerate, zip, chars, map entries, ranges with variable bounds, nested breaks and continues."""
    r = g.r
    g.w("var ws = [3, 1, 4, 1, 5, 9, 2, 6]")
    g.w('let names = ["é", "b", "日本", "d", "", "f", "g", "h"]')
    g.w("var acc = 0")
    g.w("for (i, w) in ws.enumerate() {")
    g.w("  if w == 1 {")
    g.w("    continue")
    g.w("  }")
    g.w("  acc = acc.wrap_mul(3).wrap_add(w * i)")
    g.w('  print("{i} {w} {acc} {names[i]}")')
    g.w("  if acc > 400 {")
    g.w("    break")
    g.w("  }")
    g.w("}")
    g.w("for (a, b) in ws.zip(names) {")
    g.w('  print("{a}{b}")')
    g.w("}")
    g.w("var seen: Map[Int, Int] = Map.new()")
    g.w("for w in ws {")
    g.w("  seen[w] += 1")
    g.w("}")
    g.w("for (k, v) in seen.entries() {")
    g.w("  seen[k] = v * 10 + k")
    g.w("}")
    g.w('print("{seen.show()}")')
    g.w("var n = 0")
    g.w(f"for i in 0..{r.randrange(3, 9)} {{")
    g.w("  for j in i..8 {")
    g.w("    if (i + j) % 3 == 0 {")
    g.w("      continue")
    g.w("    }")
    g.w("    if j > i + 4 {")
    g.w("      break")
    g.w("    }")
    g.w("    n += i * j")
    g.w("  }")
    g.w("}")
    g.w('print("{n}")')
    g.w("var lo = 0")
    g.w("var hi = ws.len()")
    g.w("var steps = 0")
    g.w("while lo < hi {")
    g.w("  let mid = (lo + hi) / 2")
    g.w("  steps += 1")
    g.w("  if ws[mid] < 4 {")
    g.w("    lo = mid + 1")
    g.w("  } else {")
    g.w("    hi = mid")
    g.w("  }")
    g.w("}")
    g.w('print("{lo} {hi} {steps}")')
    g.w("var q2 = 0")
    g.w("loop {")
    g.w("  q2 += 7")
    g.w("  if q2 % 5 == 0 {")
    g.w("    break")
    g.w("  }")
    g.w("}")
    g.w('print("{q2}")')
    g.w("var out = \"\"")
    g.w("for c in \"héllo wörld 日本\".chars() {")
    g.w("  if c.is_space() {")
    g.w("    continue")
    g.w("  }")
    g.w("  out += \"{c.upper()}\"")
    g.w("}")
    g.w('print("{out} {out.len()}")')
    g.w("for s in (0..5).map(|x| x * x).filter(|x| x % 2 == 0) {")
    g.w('  print("{s}")')
    g.w("}")


b_iter = _b_iter


@scoped
def _b_enum2(g):
    """Enums with payloads of several widths, derived ordering and hashing, matches that nest, enums in maps and sets."""
    r = g.r
    e1, e2 = uid(g, 'Ev'), uid(g, 'Ew')
    t1 = g.pick(['I8', 'U16', 'I32', 'U64', 'Int'])
    t2 = g.pick(['Float', 'F32'])
    g.defs.append(f"@derive(Eq, Ord, Show, Clone)\nenum {e2} {{\n  X\n  Y(Int)\n  Z(Str, Bool)\n}}")
    g.defs.append(f"@derive(Eq, Ord, Show, Clone)\nenum {e1} {{\n  P({t1})\n  Q({t1}, {t2})\n  R({e2})\n  S {{ a: Str, b: Opt[{t1}] }}\n  T\n  U((Int, Bool))\n}}")
    fn = uid(g, 'cls')
    g.defs.append(f"fn {fn}(e: {e1}) -> Str {{\n  match e {{\n    P(v) if v == {g.lit_of(t1)} => \"p-lit\"\n    P(_) => \"p\"\n    Q(a, b) if b > {g.float_lit(t2) if t2 == 'Float' else '0.5'} => \"q-big\"\n    Q(_, _) => \"q\"\n    R(Y(n)) if n > 0 => \"ry+\"\n    R(Y(_)) => \"ry\"\n    R(Z(s, true)) => \"rz-{{s}}\"\n    R(Z(_, false)) | R(X) => \"rzx\"\n    S {{ a, b: some(_) }} => \"s-some {{a}}\"\n    S {{ a: _, b: none }} => \"s-none\"\n    U((n, true)) => \"u-t{{n}}\"\n    U((_, false)) => \"u-f\"\n    T => \"t\"\n  }}\n}}")
    vals = [f"{e1}.P({g.lit_of(t1)})", f"{e1}.P(1)", f"{e1}.Q({g.lit_of(t1)}, {g.lit_of(t2)})", f"{e1}.Q(1, 0.25)", f"{e1}.R({e2}.Y(5))", f"{e1}.R({e2}.Y(-5))",
            f"{e1}.R({e2}.Z(\"é\", true))", f"{e1}.R({e2}.Z(\"k\", false))", f"{e1}.R({e2}.X)", f"{e1}.S {{ a: \"a\", b: some({g.lit_of(t1)}) }}", f"{e1}.S {{ a: \"b\", b: none }}",
            f"{e1}.T", f"{e1}.U((3, true))", f"{e1}.U((4, false))"]
    xs = g.fresh('ev')
    g.w(f"var {xs}: List[{e1}] = [{', '.join(vals)}]")
    g.w(f"for e in {xs} {{")
    g.w(f'  print("{{{fn}(e)}} {{e.show()}}")')
    g.w("}")
    g.w(f"let srt = {xs}.sorted()")
    g.w('print("{srt.show()}")')
    g.w(f'print("{{{xs}.max().show()}} {{{xs}.min().show()}} {{{xs}[0] < {xs}[1]}} {{{xs}[2] == {xs}[2]}} {{{xs}[4] > {xs}[5]}}")')
    g.w(f"var set: Set[{e1}] = Set.new()")
    g.w(f"for e in {xs} {{")
    g.w("  set.insert(e)")
    g.w("  set.insert(e)")
    g.w("}")
    g.w(f"var mp: Map[{e1}, Int] = Map.new()")
    g.w(f"for (i, e) in {xs}.enumerate() {{")
    g.w("  mp[e] += i")
    g.w("}")
    g.w('print("{set.len()} {mp.len()} {mp.get(' + xs + '[3]).show()}")')
    g.w(f'print("{{{xs}.sorted().reversed().show()}}")') if False else None


b_enum2 = _b_enum2


@scoped
def _b_layout(g):
    """Structs of fields of many widths in lists and in other structs: copies, comparisons, hashes and sorting by a key."""
    r = g.r
    name, outer = uid(g, 'Ly'), uid(g, 'Lo')
    ft = [('a', 'U8'), ('b', 'I16'), ('c', 'Float'), ('d', 'Bool'), ('e', 'U32'), ('f', 'F32'), ('g', 'I8'), ('h', 'Char'), ('i', 'Str'), ('j', 'U64'), ('k', 'I32'), ('l', 'U16')]
    r.shuffle(ft)
    ft = ft[:r.randrange(5, 12)]
    g.defs.append(f"@derive(Eq, Ord, Show, Clone)\nstruct {name} {{\n" + "".join(f"  {n}: {t}\n" for n, t in ft) + "}")
    g.defs.append(f"@derive(Eq, Show, Clone)\nstruct {outer} {{\n  first: {name}\n  count: Int\n  rest: List[{name}]\n}}")
    mk = uid(g, 'lay')

    def val(t, i):
        return {'U8': f"(({i} * 37) & 255).to[U8]()", 'I16': f"(({i} * 311) % 32000 - 16000).to[I16]()", 'Float': f"{i}.to[Float]() * 0.75 - 2.0",
                'Bool': f"{i} % 3 == 0", 'U32': f"(({i} * 100003) % 4000000000).to[U32]()", 'F32': f"{i}.to[F32]() / 3.0", 'I8': f"(({i} * 13) % 200 - 100).to[I8]()",
                'Char': f"Char.from_code(97 + ({i} % 26))", 'Str': f'"s{{{i}}}é"', 'U64': f"(({i} * 1000003) * 4294967297).to[U64]()" if False else f"{i}.to[U64]().wrap_mul(4611686018427387905)", 'I32': f"(({i} * 7919) % 2000000000 - 1000000000).to[I32]()",
                'U16': f"(({i} * 4099) % 65536).to[U16]()"}[t]
    g.defs.append(f"fn {mk}(i: Int) -> {name} {{\n  {name} {{ " + ", ".join(f"{n}: {val(t, 'i')}" for n, t in ft) + " }\n}")
    xs = g.fresh('ly')
    g.w(f"var {xs}: List[{name}] = []")
    g.w(f"for q in 0..{g.pick([3, 6, 11])} {{")
    g.w(f"  {xs}.push({mk}(q * 5 % 7))")
    g.w("}")
    n0, t0 = ft[0]
    n1, t1 = ft[1]
    g.w(f'print("{{{xs}.show()}}")')
    g.w(f"var sorted_ = {xs}.sorted()")
    g.w('print("{sorted_[0].show()} {sorted_[sorted_.len() - 1].show()}")')
    g.w(f"let o = {outer} {{ first: {xs}[0], count: {xs}.len(), rest: {xs}.drop(1) }}")
    g.w("var o2 = o")
    g.w(f"o2.first.{n0} = {xs}[1].{n0}")
    g.w(f"o2.rest[0].{n1} = {xs}[0].{n1}")
    g.w(f"o2.rest.push({xs}[0])")
    g.w('print("{o == o2} {o.show()} {o2.show()}")')
    g.w(f"var uniq: Set[{name}] = Set.new()")
    g.w(f"for x in {xs} {{")
    g.w("  uniq.insert(x)")
    g.w("}")
    g.w(f'print("{{uniq.len()}} {{{xs}.counts().len()}} {{{xs}.unique().len()}} {{{xs}.index_of({xs}[1]).show()}}")')
    k = r.choice([n for n, t in ft if t not in ('Bool',)])
    g.w(f"let by = {xs}.sort_by(|x| x.{k})")
    g.w('print("{by.map(|x| x.' + ft[0][0] + ').show()}")')


b_layout = _b_layout
