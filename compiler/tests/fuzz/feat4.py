"""Self-checking blocks: laws that must hold on every backend (a line `CHECKFAIL ...` in the output is a bug whatever the other backends print),
and collections run against a model made of lists. These find the bugs that all backends share (the checker, lowering, the interpreter)."""
import gen as G
from feat import uid, from_i, num_types, update_stmt


def check(g, cond, what):
    g.w(f"if not ({cond}) {{")
    g.w(f'  print("CHECKFAIL {what}")')
    g.w("}")


def b_laws_int(g):
    r = g.r
    for t in [x for x in g.types if x in G.INTS]:
        w, sg = G.BITS[t], G.signed(t)
        a, b = g.fresh('la'), g.fresh('lb')
        g.w(f"let {a}: {t} = {g.expr_of(t, 2)}")
        g.w(f"let {b}: {t} = {g.expr_of(t, 2)}")
        n = g.fresh('ln')
        g.w(f"let {n}: Int = {g.iexp('Int', 1)}")
        guard = f"{b} != 0 and {b} != -1" if sg else f"{b} != 0"
        g.w(f"if {guard} {{")
        check_inner = f"({a} / {b}).wrap_mul({b}).wrap_add({a} % {b}) == {a}"
        g.w(f'  if not ({check_inner}) {{')
        g.w(f'    print("CHECKFAIL divmod {t}")')
        g.w("  }")
        g.w("}")
        check(g, f"{a}.rotate_left({n}).rotate_right({n}) == {a}", f"rotate {t}")
        check(g, f"{a}.byte_swap().byte_swap() == {a} and {a}.reverse_bits().reverse_bits() == {a}", f"swap {t}")
        check(g, f"{a}.popcount() + (~{a}).popcount() == {w}", f"popcount {t}")
        check(g, f"{a}.wrap_add({b}).wrap_sub({b}) == {a}", f"addsub {t}")
        check(g, f"{a}.wrap_mul({b}) == {b}.wrap_mul({a}) and {a}.wrap_add({b}) == {b}.wrap_add({a})", f"commute {t}")
        check(g, f"({a} & {b}) | ({a} ^ {b}) == ({a} | {b})", f"bitlaw {t}")
        check(g, f"~(~{a}) == {a} and {a} ^ {a} == 0", f"not {t}")
        check(g, f"{a}.leading_zeros() + {a}.trailing_zeros() <= {w} * 2", f"zeros {t}")
        check(g, f"{a}.leading_zeros() == {a}.reverse_bits().trailing_zeros()", f"clz {t}")
        # shifts against multiplication and division for amounts in range
        k = g.fresh('lk')
        g.w(f"let {k}: Int = {n} & {w - 1}")
        if not sg:
            check(g, f"({a} << {k}) >> {k} == ({a} & ({G.tmax(t)} >> {k}))", f"shl-shr {t}")
        check(g, f"{a} >> {k} == {a} >> {k}.to[Int]()", f"shr {t}")
        # text round trips
        check(g, f"{a}.hex().len() > 0 and {a}.bin().len() > 0 and {a}.radix(10) == \"{{{a}}}\"", f"radix {t}")
        if t == 'Int':
            check(g, f"\"{{{a}}}\".parse_int() == some({a})", "parse Int")
            check(g, f"{a}.radix(16) == {a}.hex()", "hex Int") if False else None
        # conversion round trips through a wider type
        if w < 64:
            wide = 'Int'
            check(g, f"{a}.to[{wide}]().to[{t}]() == {a}", f"widen {t}")
            check(g, f"({a}.to[{wide}]() < 0) == ({a} < 0)", f"sign {t}")
        if w == 64 and sg:
            check(g, f"{a}.to[Float]().to[Float]() == {a}.to[Float]()", "float conv")


def b_laws_float(g):
    r = g.r
    for t in [x for x in g.types if x in G.FLOATS]:
        a, b = g.fresh('fa'), g.fresh('fb')
        g.w(f"let {a}: {t} = {g.fexp(t, 2)}")
        g.w(f"let {b}: {t} = {g.fexp(t, 2)}")
        check(g, f"({a}.is_nan() or {a} == {a})", f"nan {t}")
        check(g, f"({a} + {b}).bits() == ({b} + {a}).bits() or ({a} + {b}).is_nan()", f"fadd {t}")
        check(g, f"{a}.floor() <= {a} or {a}.is_nan()", f"floor {t}")
        check(g, f"{a}.ceil() >= {a} or {a}.is_nan()", f"ceil {t}")
        check(g, f"({a}.trunc() == {a}.floor() or {a}.trunc() == {a}.ceil()) or {a}.is_nan()", f"trunc {t}")
        check(g, f"{a}.abs() >= 0.0 or {a}.is_nan()", f"abs {t}")
        check(g, f"({a} < {b}) == ({b} > {a}) and ({a} <= {b}) == ({b} >= {a})", f"order {t}")
        check(g, f"{a}.min({b}) <= {a}.max({b}) or {a}.is_nan() or {b}.is_nan()", f"minmax {t}")
        check(g, f"({a} * 1.0).bits() == {a}.bits() or {a}.is_nan()", f"mul1 {t}")
        check(g, f"(-(-{a})).bits() == {a}.bits() or {a}.is_nan()", f"neg {t}")
        if t == 'Float':
            check(g, f"Float.from_bits({a}.bits()).bits() == {a}.bits()", "bits")
            check(g, f"{a}.to[F32]().to[Float]().to[F32]() == {a}.to[F32]() or {a}.to[F32]().is_nan()", "f32 conv")
        check(g, f"\"{{{a}}}\".parse_float().unwrap_or(0.0) == {a} or {a}.is_nan() or \"{{{a}}}\".parse_float().is_none()", f"print-parse {t}") if t == 'Float' else None


def b_laws_str(g):
    r = g.r
    s, u = g.fresh('ls'), g.fresh('lu')
    g.w(f"let {s}: Str = {g.sexp(3)}")
    g.w(f"let {u}: Str = {g.sexp(2)}")
    check(g, f"{s}.rev().rev() == {s}", "rev")
    check(g, f"{s}.upper().lower() == {s}.lower()", "case")
    check(g, f"{s}.len() == {s}.chars().len()", "len chars")
    check(g, f"({s} + {u}).len() == {s}.len() + {u}.len()", "concat len")
    check(g, f"{s}.to_bytes().text() == some({s})", "bytes text")
    check(g, f"{s}.chars().map(|c| \"{{c}}\").join(\"\") == {s}", "chars join")
    i = g.fresh('li')
    g.w(f"for {i} in 0..={s}.len() {{")
    g.w(f"  if {s}[0..{i}] + {s}[{i}..{s}.len()] != {s} {{")
    g.w('    print("CHECKFAIL slice split")')
    g.w("  }")
    g.w("}")
    check(g, f"{s}.find({u}).is_none() or {s}.contains({u})", "find contains")
    check(g, f"{s}.contains({u}) == {s}.find({u}).is_some() or {u}.is_empty()", "contains find")
    check(g, f"{u}.is_empty() or {s}.split({u}).join({u}) == {s}", "split join")
    check(g, f"{s}.replace({u}, {u}) == {s}", "replace same")
    check(g, f"{s}.trim().len() <= {s}.len() and {s}.trim().trim() == {s}.trim()", "trim")
    check(g, f"({s} + {u}).starts_with({s}) and ({s} + {u}).ends_with({u})", "starts ends")
    check(g, f"{s}.repeat(3).len() == {s}.len() * 3", "repeat")
    check(g, f"({s} < {u}) == ({u} > {s}) and ({s} == {u}) == ({u} == {s})", "str order")
    check(g, f"{s}.to_bytes().len() >= {s}.len()", "bytes len")
    check(g, f"\"{{{s}.len()}}\".parse_int() == some({s}.len())", "len parse")


def b_laws_list(g):
    r = g.r
    t = g.pick([x for x in g.types if x in G.INTS] or ['Int'])
    n = g.pick([0, 1, 2, 5, 9, 20])
    xs = g.fresh('lx')
    i = g.fresh('i')
    g.w(f"var {xs}: List[{t}] = []")
    g.w(f"for {i} in 0..{n} {{")
    g.w(f"  {xs}.push({from_i(g, t, i + ' * 7 % 13')})" if False else f"  {xs}.push({from_i(g, t, '(' + i + ' * 7 + 3) % 13')})")
    g.w("}")
    s = g.fresh('sorted')
    g.w(f"let {s} = {xs}.sorted()")
    check(g, f"{s}.len() == {xs}.len()", "sorted len")
    j = g.fresh('j')
    g.w(f"for {j} in 1..{s}.len() {{")
    g.w(f"  if {s}[{j} - 1] > {s}[{j}] {{")
    g.w('    print("CHECKFAIL sorted order")')
    g.w("  }")
    g.w("}")
    check(g, f"{xs}.counts() == {s}.counts()", "sorted multiset")
    check(g, f"{xs}.reversed().reversed() == {xs}", "reverse twice")
    check(g, f"{xs}.map(|x| x).len() == {xs}.len() and {xs}.map(|x| x) == {xs}", "map id")
    check(g, f"{xs}.filter(|x| true) == {xs} and {xs}.filter(|x| false).is_empty()", "filter")
    check(g, f"{xs}.take(3) + {xs}.drop(3) == {xs}", "take drop")
    check(g, f"{xs}.enumerate().len() == {xs}.len() and {xs}.zip({xs}).len() == {xs}.len()", "enumerate zip")
    check(g, f"{xs}.unique().len() == {xs}.counts().len()", "unique counts")
    check(g, f"{xs}.fold(0, |a, x| a + 1) == {xs}.len()", "fold count")
    check(g, f"{xs}.count(|x| x == {xs}[0]) == {xs}.counts()[{xs}[0]]" if n > 0 else "true", "count")
    if n > 0:
        check(g, f"{xs}.max().unwrap() == {s}[{s}.len() - 1] and {xs}.min().unwrap() == {s}[0]", "min max")
        check(g, f"{xs}.contains({xs}[{n - 1}]) and {xs}.index_of({xs}[{n - 1}]).is_some()", "contains")
        check(g, f"{xs}.sort_by(|x| x) == {s}", "sort_by key")
        check(g, f"{xs}.sort_by(|a, b| b.cmp(a)) == {s}.reversed()", "sort_by cmp")
        check(g, f"{xs}.windows(2).len() == (if {n} >= 2 {{ {n} - 1 }} else {{ 0 }})", "windows")
        check(g, f"{xs}.chunks(3).map(|c| c.len()).fold(0, |a, x| a + x) == {n}", "chunks")
        check(g, f"{xs}.runs().map(|r| r.1).fold(0, |a, x| a + x) == {n}", "runs")


def b_model(g):
    """A Map, a Set, a Deque and a Heap driven by the same random operations as a list model."""
    r = g.r
    steps = g.pick([10, 30, 60])
    seq = g.fresh('lc')
    g.w(f"var {seq}: Int = {g.r.randrange(1, 1000)}")
    m, ml = g.fresh('mm'), g.fresh('ml')
    g.w(f"var {m}: Map[Int, Int] = Map.new()")
    g.w(f"var {ml}: List[(Int, Int)] = []")      # the model: kept sorted by key
    st, sl = g.fresh('ms'), g.fresh('msl')
    g.w(f"var {st}: Set[Int] = Set.new()")
    g.w(f"var {sl}: List[Int] = []")
    dq, dl = g.fresh('md'), g.fresh('mdl')
    g.w(f"var {dq}: deque.Deque[Int] = deque.Deque.new()")
    g.w(f"var {dl}: List[Int] = []")
    hp, hl = g.fresh('mh'), g.fresh('mhl')
    g.w(f"var {hp}: heap.Heap[Int] = heap.Heap.new()")
    g.w(f"var {hl}: List[Int] = []")
    i = g.fresh('i')
    g.w(f"for {i} in 0..{steps} {{")
    g.w(f"  {seq} = ({seq} * 1103515245 + 12345) % 2147483648")
    g.w(f"  let op = {seq} / 65536 % 8")
    g.w(f"  let key = {seq} / 7 % 23")
    g.w(f"  let val = {seq} % 1000")
    # map vs sorted list of pairs
    g.w("  if op < 4 {")
    g.w(f"    {m}[key] = val")
    g.w("    var found = false")
    g.w(f"    for q in 0..{ml}.len() {{")
    g.w(f"      if {ml}[q].0 == key {{")
    g.w(f"        {ml}[q] = (key, val)")
    g.w("        found = true")
    g.w("      }")
    g.w("    }")
    g.w("    if not found {")
    g.w(f"      {ml}.push((key, val))")
    g.w(f"      {ml} = {ml}.sort_by(|p| p.0)")
    g.w("    }")
    g.w("  } else if op < 6 {")
    g.w(f"    let had = {m}.remove(key)")
    g.w(f"    let before = {ml}.len()")
    g.w(f"    {ml} = {ml}.filter(|p| p.0 != key)")
    g.w(f"    if had.is_some() != ({ml}.len() < before) {{")
    g.w('      print("CHECKFAIL map remove")')
    g.w("    }")
    g.w("  } else {")
    g.w(f"    var want: Opt[Int] = none")
    g.w(f"    for p in {ml} {{")
    g.w("      if p.0 == key {")
    g.w("        want = some(p.1)")
    g.w("      }")
    g.w("    }")
    g.w(f"    if {m}.get(key) != want or {m}.contains(key) != want.is_some() {{")
    g.w('      print("CHECKFAIL map get")')
    g.w("    }")
    g.w("  }")
    # set
    g.w("  if op % 2 == 0 {")
    g.w(f"    let fresh = {st}.insert(key)")
    g.w(f"    if fresh == {sl}.contains(key) {{")
    g.w('      print("CHECKFAIL set insert")')
    g.w("    }")
    g.w(f"    if fresh {{")
    g.w(f"      {sl}.push(key)")
    g.w("    }")
    g.w("  } else {")
    g.w(f"    let gone = {st}.remove(key)")
    g.w(f"    if gone != {sl}.contains(key) {{")
    g.w('      print("CHECKFAIL set remove")')
    g.w("    }")
    g.w(f"    {sl} = {sl}.filter(|x| x != key)")
    g.w("  }")
    # deque
    g.w("  if op == 0 or op == 5 {")
    g.w(f"    {dq}.push_back(val)")
    g.w(f"    {dl}.push(val)")
    g.w("  } else if op == 1 or op == 6 {")
    g.w(f"    {dq}.push_front(val)")
    g.w(f"    {dl}.insert(0, val)")
    g.w("  } else if op == 2 {")
    g.w(f"    let a = {dq}.pop_front()")
    g.w(f"    let b: Opt[Int] = if {dl}.is_empty() {{ none }} else {{ some({dl}.remove(0)) }}")
    g.w("    if a != b {")
    g.w('      print("CHECKFAIL deque pop_front")')
    g.w("    }")
    g.w("  } else if op == 3 {")
    g.w(f"    let a = {dq}.pop_back()")
    g.w(f"    let b = {dl}.pop()")
    g.w("    if a != b {")
    g.w('      print("CHECKFAIL deque pop_back")')
    g.w("    }")
    g.w("  }")
    g.w(f"  if {dq}.len() != {dl}.len() {{")
    g.w('    print("CHECKFAIL deque len")')
    g.w("  }")
    g.w(f"  if {dl}.len() > 0 and ({dq}[0] != {dl}[0] or {dq}[{dl}.len() - 1] != {dl}[{dl}.len() - 1]) {{")
    g.w('    print("CHECKFAIL deque index")')
    g.w("  }")
    # heap
    g.w("  if op < 5 {")
    g.w(f"    {hp}.push(val)")
    g.w(f"    {hl}.push(val)")
    g.w("  } else {")
    g.w(f"    let top = {hp}.pop()")
    g.w(f"    var want: Opt[Int] = none")
    g.w(f"    if not {hl}.is_empty() {{")
    g.w(f"      let mx = {hl}.max().unwrap()")
    g.w(f"      want = some(mx)")
    g.w(f"      {hl}.remove({hl}.index_of(mx).unwrap())")
    g.w("    }")
    g.w("    if top != want {")
    g.w('      print("CHECKFAIL heap pop")')
    g.w("    }")
    g.w("  }")
    g.w("}")
    check(g, f"{m}.len() == {ml}.len() and {m}.entries() == {ml}", "map final")
    check(g, f"{st}.to_list() == {sl}.sorted() and {st}.len() == {sl}.len()", "set final")
    check(g, f"{dq}.to_list() == {dl}", "deque final")
    check(g, f"{hp}.into_sorted() == {hl}.sorted()", "heap final")
    g.w(f'print("{{{m}.len()}} {{{st}.len()}} {{{dq}.len()}} {{{hp}.len()}}")')


def b_comptime(g):
    """A pure function made of a random expression, evaluated by `comptime`, by a call and through a closure: the three must agree."""
    from blocks import Prog
    r = g.r
    for _ in range(g.pick([1, 2])):
        t = g.pick([x for x in g.types if x in G.INTS or x in G.FLOATS])
        nm = uid(g, 'ct')
        sub = Prog(r.randrange(1 << 30))
        sub.types = [t] if t == 'Int' else [t, 'Int']
        sub.n = 0
        sub.declare('a', t)
        sub.declare('b', t)
        sub.declare('n', 'Int')
        sub.lines = []
        sub.ind = 1
        for _ in range(r.randrange(0, 3)):
            n = sub.fresh('t')
            e = sub.expr_of(t, 3)
            sub.w(f"let {n}: {t} = {e}")
            sub.declare(n, t)
        e = sub.expr_of(t, 3)
        body = "\n".join(sub.lines)
        g.defs.append(f"fn {nm}(a: {t}, b: {t}, n: Int) -> {t} {{\n{body}\n  {e}\n}}")
        la, lb, ln = g.lit_of(t), g.lit_of(t), g.int_lit('Int')
        cn = nm.upper().replace('CT', 'CTK')
        g.defs.append(f"const {cn}: {t} = comptime {nm}({la}, {lb}, {ln})")
        va, vb = g.fresh('ca'), g.fresh('cb')
        g.w(f"let {va}: {t} = {la}")
        g.w(f"let {vb}: {t} = {lb}")
        g.w(f'print("{{{cn}}}")')
        vn = g.fresh('cn')
        g.w(f"let {vn}: Int = {ln}")
        f = g.fresh('cf')
        g.w(f"let {f} = |x: {t}, y: {t}| {nm}(x, y, {vn})")
        if t in G.FLOATS:
            cond = f"({cn}.bits() == {nm}({va}, {vb}, {vn}).bits() and {cn}.bits() == {f}({va}, {vb}).bits()) or ({cn}.is_nan() and {nm}({va}, {vb}, {vn}).is_nan())"
        else:
            cond = f"{cn} == {nm}({va}, {vb}, {vn}) and {cn} == {f}({va}, {vb})"
        check(g, cond, f"comptime {t}")


CODES = [0x41, 0x7A, 0x20, 0x30, 0xE9, 0xC0, 0xDF, 0x3A9, 0x3C9, 0x416, 0x65E5, 0x1F600, 0x10FFFF, 0xD7FF, 0xE000, 0x7F, 0x80, 0xFF, 0x100, 0x130, 0x2028]


def b_chars(g):
    """Characters: the code, the classes, the case, the text and the UTF-8 length of characters across the planes."""
    r = g.r
    cs = r.sample(CODES, 6)
    i = g.fresh('i')
    g.w(f"for code in [{', '.join(str(c) for c in cs)}] {{")
    g.w("  let c = Char.from_code(code)")
    g.w('  print("{code} {c} {c.code()} {c.is_alpha()} {c.is_digit()} {c.is_space()} {c.is_upper()} {c.is_lower()} {c.upper()} {c.lower()} {c.swapcase()}")')
    g.w('  print("{"{c}".len()} {"{c}".to_bytes().len()} {"{c}".to_bytes().show()} {Char.try_from_code(code).show()}")')
    g.w('  print("{c < \'a\'} {c == c.upper()} {(c.code() & 255)} {"{c}{c}".rev()}")')
    g.w("}")
    g.w('print("{Char.try_from_code(1114112).show()} {Char.try_from_code(55296).show()} {Char.try_from_code(-1).show()}")')
    g.w('print("{\'7\'.digit()} {\'a\'.is_alpha()}")')


def b_builtins(g):
    """`min`, `max`, `abs`, `gcd`, `pow` and the integer methods that go with them, on values at the edges."""
    r = g.r
    a, b = g.fresh('ba'), g.fresh('bb')
    g.w(f"let {a}: Int = {g.iexp('Int', 2)}")
    g.w(f"let {b}: Int = {g.iexp('Int', 2)}")
    g.w(f'print("{{min({a}, {b})}} {{max({a}, {b})}} {{{a}.min({b})}} {{{a}.max({b})}}")')
    g.w(f"if {a} > -9223372036854775807 {{")
    g.w(f'  print("{{abs({a})}} {{{a}.abs()}}")')
    g.w("}")
    g.w(f"if {a} > -9223372036854775807 and {b} > -9223372036854775807 {{")
    g.w(f'  print("{{gcd({a}, {b})}} {{{a}.gcd({b})}}")')
    g.w("}")
    g.w(f"let sm: Int = {a} % 11")
    g.w(f'print("{{pow(sm, 5)}} {{sm.pow(3)}} {{sm ** 2}} {{2 ** ({b} & 62)}} {{(-2) ** ({b} & 63 & 1 | 62)}}")')
    g.w(f'print("{{{a}.digits().len()}} {{{a}.radix(2).len()}} {{{a}.radix(36)}} {{(-{a} / 3).show()}}")') if False else None
    g.w(f"if {a} > -9223372036854775807 {{")
    g.w(f'  print("{{{a}.digits().show()}} {{{a}.radix(36)}} {{{a}.hex()}}")')
    g.w("}")
    g.w(f'print("{{math.clamp({a}, -100, 100)}} {{math.min({a}, {b})}} {{math.max({a}, {b})}}")')
    t = g.pick([x for x in g.types if x in G.FLOATS] or ['Float'])
    if t in g.types:
        fa, fb = g.fresh('bf'), g.fresh('bg')
        g.w(f"let {fa}: {t} = {g.fexp(t, 2)}")
        g.w(f"let {fb}: {t} = {g.fexp(t, 2)}")
        g.w(f'print("{{math.min({fa}, {fb})}} {{math.max({fa}, {fb})}} {{math.clamp({fa}, -1.0, 1.0)}} {{{fa}.min({fb})}} {{{fa}.max({fb})}}")')
        if t == 'Float':
            g.w(f'print("{{{fa}.powf({fb})}} {{math.hypot({fa}, {fb})}} {{{fa}.atan2({fb})}} {{math.copysign({fa}, {fb})}} {{math.fmod({fa}, {fb})}} {{{fa} % {fb}}}")')
            g.w(f'print("{{math.round_half_even({fa})}} {{math.signum({fa})}} {{math.is_finite({fa})}} {{math.is_inf({fa})}} {{math.fract({fa})}} {{math.trunc({fa})}}")')


def _digits(g, n):
    d = ''.join(str(g.r.randrange(10)) for _ in range(n))
    d = d.lstrip('0') or '0'
    return ('-' if g.chance(0.3) and d != '0' else '') + d


def b_lib(g):
    """Library code run as a workload (big numbers, compression, hashes, base64, the seeded generator), with laws that must hold."""
    r = g.r
    k = g.pick(['bigint', 'bigint', 'compress', 'hash', 'base64', 'rand', 'bigint2'])
    if k in ('bigint', 'bigint2'):
        g.w("if true {")
        a, b = _digits(g, g.pick([1, 5, 19, 20, 40, 100])), _digits(g, g.pick([1, 5, 19, 20, 40, 100]))
        g.w(f'  let x = bigint.parse("{a}").unwrap()')
        g.w(f'  let y = bigint.parse("{b}").unwrap()')
        g.w('  print("{x} {y} {x + y} {x - y} {x * y}")')
        for cond, what in [("x * y == y * x", "mul comm"), ("x + y - y == x", "add sub"), ("(x + y) * (x - y) == x * x - y * y", "square diff"),
                           ("x.pow(3) == x * x * x", "pow"), ("x.shl(13).shr(13) == x", "shl shr"), ("bigint.parse_hex(x.hex()).unwrap() == x or x.is_neg()", "hex"),
                           ("bigint.parse(x.radix(10)).unwrap() == x", "radix"), ("bigint.parse_radix(x.radix(7), 7).unwrap() == x", "radix7"),
                           ("x.gcd(y) == y.gcd(x)", "gcd"), ("x.abs().isqrt() * x.abs().isqrt() <= x.abs()", "isqrt"),
                           ("x.bit_and(y).bit_or(x.bit_xor(y)) == x.bit_or(y)", "bits")]:
            g.w(f"  if not ({cond}) {{")
            g.w(f'    print("CHECKFAIL bigint {what}")')
            g.w("  }")
        g.w("  if not y.is_zero() {")
        g.w("    let (q, m) = x.divmod(y)")
        g.w("    if q * y + m != x {")
        g.w('      print("CHECKFAIL bigint divmod")')
        g.w("    }")
        g.w('    print("{q} {m} {x.divmod_floor(y).0} {x.mod_floor(y)}")')
        g.w("  }")
        g.w('  print("{x.bits()} {x.sign()} {x.count_ones()} {x.trailing_zeros()} {x.to_int().show()} {x.hex()} {x.abs().isqrt()} {x.bit_not()}")')
        if k == 'bigint2':
            g.w('  let m = bigint.parse("1000000007").unwrap()')
            g.w('  print("{x.modpow(bigint.of(65537), m)} {x.modinv(m).show()} {x.lcm(y)}")')
        g.w("}")
    elif k == 'compress':
        n = g.pick([0, 1, 7, 100, 1000, 5000])
        step = g.pick([1, 3, 7, 251])
        mod = g.pick([2, 5, 17, 256])
        g.w("if true {")
        g.w(f"  let raw = Bytes.of((0..{n}).map(|i| (i * {step} / 3 + i % 7) % {mod}))")
        for fn_, un in [("gzip", "gunzip"), ("deflate", "inflate"), ("zlib", "unzlib")]:
            g.w(f"  let c_{fn_} = compress.{fn_}(raw)")
            g.w(f'  print("{fn_} {{c_{fn_}.len()}} {{hash.crc32_bytes(c_{fn_})}} {{hash.xxh64_bytes(c_{fn_}, 7)}}")')
            g.w(f"  match compress.{un}(c_{fn_}) {{")
            g.w("    ok(back) => {")
            g.w("      if back != raw {")
            g.w(f'        print("CHECKFAIL {fn_} roundtrip")')
            g.w("      }")
            g.w("    }")
            g.w('    err(e) => print("CHECKFAIL decode error")')
            g.w("  }")
        g.w('  print("{compress.adler32(raw)} {hash.crc32_bytes(raw)}")')
        g.w("}")
    elif k == 'hash':
        n = g.pick([0, 1, 3, 55, 56, 64, 100, 1000])
        g.w("if true {")
        g.w(f"  let raw = Bytes.of((0..{n}).map(|i| (i * 131 + {g.pick([0, 5, 77])}) % 256))")
        g.w('  print("{hash.hex(hash.sha256_bytes(raw).to_list())} {hash.crc32_bytes(raw)} {hash.xxh64_bytes(raw, 0)} {hash.xxh64_bytes(raw, 12345)}")')
        g.w('  print("{hash.sha256("abc")} {hash.crc32("héllo")} {hash.fnv("héllo")} {hash.xxh64("héllo")}")')
        g.w("  var h = hash.Xxh64.new(9)")
        g.w("  h.update(raw, 0, raw.len() / 2)")
        g.w("  h.update(raw, raw.len() / 2, raw.len())")
        g.w("  if h.digest() != hash.xxh64_bytes(raw, 9) {")
        g.w('    print("CHECKFAIL xxh64 streaming")')
        g.w("  }")
        g.w("}")
    elif k == 'base64':
        n = g.pick([0, 1, 2, 3, 4, 5, 30, 257])
        g.w("if true {")
        g.w(f"  let raw = Bytes.of((0..{n}).map(|i| (i * 53 + 7) % 256))")
        g.w("  let e = base64.encode_bytes(raw, false)")
        g.w("  let u = base64.encode_bytes(raw, true)")
        g.w('  print("{e} {u}")')
        g.w("  if base64.decode_bytes(e).unwrap() != raw or base64.decode_bytes(u).unwrap() != raw {")
        g.w('    print("CHECKFAIL base64 roundtrip")')
        g.w("  }")
        g.w('  print("{base64.encode("héllo wörld")} {base64.decode("aGk=").show()} {base64.decode("!!").is_err()}")')
        g.w("}")
    else:
        seed = g.int_lit('Int')
        g.w("if true {")
        g.w(f"  var s = rand.seeded({seed})")
        g.w('  print("{s.bytes(8).show()} {s.bytes(3).show()}")')
        g.w(f"  with rand = rand.seeded({seed}) {{")
        g.w('    print("{rand.int(0, 1000)} {rand.int(-5, 5)} {rand.below(10)} {rand.float()} {rand.hex(4)} {rand.token(6)}")')
        g.w("    var xs = [1, 2, 3, 4, 5, 6, 7, 8]")
        g.w("    rand.shuffle(mut xs)")
        g.w('    print("{xs.show()} {rand.choice(xs).show()} {rand.bytes(4).show()}")')
        g.w("  }")
        g.w("}")


def _b_constgen(g):
    """Types that take a whole number (`siq topic constgen`): widths in the type, arithmetic on them, conversions between instances."""
    r = g.r
    name = uid(g, 'Bt')
    g.defs.append(
        f"@derive(Eq, Show, Clone)\nstruct {name}[const W: Int] {{\n  v: Int\n}}\n"
        f"impl[const W: Int] {name}[W] {{\n"
        f"  fn of(x: Int) -> {name}[W] where W >= 1, W <= 62 {{\n    {name} {{ v: x & ((1 << W) - 1) }}\n  }}\n"
        f"  fn width(self) -> Int {{\n    W\n  }}\n"
        f"  fn add(self, o: {name}[W]) -> {name}[W] {{\n    {name} {{ v: (self.v + o.v) & ((1 << W) - 1) }}\n  }}\n"
        f"  fn mul(self, o: {name}[W]) -> {name}[W] {{\n    {name} {{ v: (self.v * o.v) & ((1 << W) - 1) }}\n  }}\n"
        f"  fn neg(self) -> {name}[W] {{\n    {name} {{ v: (0 - self.v) & ((1 << W) - 1) }}\n  }}\n"
        f"  fn zext[const V: Int](self) -> {name}[V] where V >= W {{\n    {name} {{ v: self.v }}\n  }}\n"
        f"  fn cat[const M: Int](self, lo: {name}[M]) -> {name}[W + M] {{\n    {name} {{ v: (self.v << M) | lo.v }}\n  }}\n"
        f"  fn top(self) -> Int {{\n    (self.v >> (W - 1)) & 1\n  }}\n"
        f"}}\n"
        f"fn {name.lower()}sum[const N: Int](x: {name}[N], y: {name}[N]) -> Int {{\n  x.add(y).v + N\n}}")
    w1, w2 = g.pick([1, 3, 4, 8, 12, 16, 24]), g.pick([2, 5, 7, 9, 20])
    g.w(f"let ba: {name}[{w1}] = {name}.of({g.iexp('Int', 2)})")
    g.w(f"let bb: {name}[{w1}] = {name}.of({g.iexp('Int', 2)})")
    g.w(f"let bc: {name}[{w2}] = {name}.of({g.iexp('Int', 2)})")
    g.w(f'print("{{ba.show()}} {{bb.show()}} {{bc.show()}} {{ba.add(bb).show()}} {{ba.mul(bb).show()}} {{ba.neg().show()}} {{ba.top()}} {{ba.width()}} {{bc.width()}}")')
    g.w(f"let bd = ba.cat(bc)")
    g.w(f'print("{{bd.v}} {{bd.width()}} {{ba.zext[{w1 + 5}]().show()}} {{ba.zext[{w1 + 5}]().width()}} {{{name.lower()}sum(ba, bb)}}")')
    g.w(f'print("{{ba == bb}} {{ba == ba.zext[{w1}]()}}")')


def _b_closure2(g):
    """Closures that keep state, that are stored in structs and lists, returned from functions, and passed down."""
    r = g.r
    mk = uid(g, 'mkc')
    g.defs.append(f"fn {mk}(start: Int, step: Int) -> || -> Int {{\n  let n = Shared.new(start)\n  || n.modify(|v| (v.wrap_add(step), v.wrap_add(step)))\n}}")
    st = uid(g, 'Cl')
    g.defs.append(f"struct {st} {{\n  f: |Int| -> Int\n  name: Str\n}}")
    comp = uid(g, 'comp')
    g.defs.append(f"fn {comp}(f: |Int| -> Int, g: |Int| -> Int) -> |Int| -> Int {{\n  |x| g(f(x))\n}}")
    k1, k2 = g.pick([2, 3, 7]), g.pick([1, 5, 11])
    g.w(f"var cl1 = {mk}({g.int_lit('Int')}, {k1})")
    g.w('print("{cl1()} {cl1()} {cl1()}")')
    g.w(f"var cl2 = {mk}(0, {k2})")
    g.w('print("{cl2()} {cl1()} {cl2()}")')
    g.w(f"let ks = {g.iexp('Int', 2)}")
    g.w(f"let fs = [{st} {{ f: |x| x.wrap_add(ks), name: \"add\" }}, {st} {{ f: |x| x.wrap_mul({k1}), name: \"mul\" }}, {st} {{ f: |x| x ^ ks, name: \"xor\" }}]")
    g.w("var acc = 1")
    g.w("for c in fs {")
    g.w("  acc = (c.f)(acc)")
    g.w('  print("{c.name} {acc}")')
    g.w("}")
    g.w(f"let both = {comp}(fs[0].f, fs[1].f)")
    g.w('print("{both(3)} {both(-3)} {(' + comp + '(both, both))(1)}")')
    g.w("var total = 0")
    g.w("[1, 2, 3].for_each(|x| total += x * x)")
    g.w("let evens = (0..20).filter(|x| x % 2 == 0).map(|x| x * x).fold(0, |a, x| a + x)")
    g.w('print("{total} {evens}")')


def b_closure2(g):
    g.w("if true {")
    g.push_scope()
    g.ind += 1
    _b_closure2(g)
    g.ind -= 1
    g.pop_scope()
    g.w("}")


def _b_floatkeys(g):
    """Float keys: the total order puts -0.0 before 0.0 and a NaN last and equal to a NaN."""
    g.w("var fm: Map[Float, Int] = Map.new()")
    g.w("var fs: Set[Float] = Set.new()")
    g.w("let nanv = 0.0 / 0.0")
    g.w("let ks = [1.5, -0.0, 0.0, nanv, 1.0 / 0.0, -1.0 / 0.0, 2.5, -0.0, nanv, 5e-324, -5e-324]")
    g.w("for i in 0..ks.len() {")
    g.w("  fm[ks[i]] += i + 1")
    g.w("  fs.insert(ks[i])")
    g.w("}")
    g.w('print("{fm.show()} {fs.show()} {fm.len()} {fs.len()} {fm.get(nanv).show()} {fm.get(0.0).show()} {fm.get(-0.0).show()}")')
    g.w('print("{ks.sorted().show()} {ks.max().show()} {ks.min().show()} {ks.unique().show()} {ks.counts().show()}")')
    g.w('print("{ks.sort_by(|x| x).show()} {ks.index_of(nanv).show()} {ks.contains(nanv)} {ks.reversed().sorted() == ks.sorted()}")')
    g.w("var tl: List[(Float, Int)] = []")
    g.w("for i in 0..ks.len() {")
    g.w("  tl.push((ks[i], i))")
    g.w("}")
    g.w('print("{tl.sorted().show()} {tl.max().show()}")')


PARSE_STRS = ['""', '" "', '"0"', '"-0"', '"+0"', '"007"', '"1_000"', '"0x1f"', '"0b11"', '"1e3"', '"1.5"', '".5"', '"5."', '"-.5e-2"', '"inf"', '"-inf"', '"NaN"', '"nan"',
              '"1e400"', '"1e-400"', '"9223372036854775807"', '"9223372036854775808"', '"-9223372036854775808"', '"-9223372036854775809"', '"18446744073709551616"', '"12abc"',
              '" 12"', '"12 "', '"٣"', '"１２"', '"1,5"', '"--1"', '"0.1e1"', '"4.9e-324"', '"1.7976931348623157e308"', '"1.7976931348623159e308"', '"0.30000000000000004"']


def _b_parse(g):
    """Parsing of numbers from tricky texts: the same Some/None and the same values everywhere."""
    xs = g.r.sample(PARSE_STRS, 12)
    g.w(f"for s in [{', '.join(xs)}] {{")
    g.w('  print("{s} {s.parse_int().show()} {s.parse_float().show()} {s.int_or(-1)} {s.float_or(-1.5)}")')
    g.w("}")


def b_constgen(g):
    g.w("if true {")
    g.push_scope()
    g.ind += 1
    _b_constgen(g)
    g.ind -= 1
    g.pop_scope()
    g.w("}")


def b_floatkeys(g):
    g.w("if true {")
    g.push_scope()
    g.ind += 1
    _b_floatkeys(g)
    g.ind -= 1
    g.pop_scope()
    g.w("}")


def b_parse(g):
    g.w("if true {")
    g.push_scope()
    g.ind += 1
    _b_parse(g)
    g.ind -= 1
    g.pop_scope()
    g.w("}")
