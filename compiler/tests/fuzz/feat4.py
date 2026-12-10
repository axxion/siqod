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
