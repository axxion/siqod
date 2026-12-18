"""More feature blocks: Buf, Array, SIMD, fixint, tasks and the deliberate trap at the end of a program (see feat.py)."""
import gen as G
from feat import uid, from_i, num_types, update_stmt


def b_buf(g):
    r = g.r
    t = g.pick(['U8', 'I8', 'U16', 'I16', 'I32', 'U32', 'F32', 'Float', 'U64', 'Int'])
    n = g.pick([4, 7, 16, 33])
    b = g.fresh('bf')
    i = g.fresh('i')
    g.w(f"var {b}: Buf[{t}] = Buf.new({n})")
    g.w(f"for {i} in 0..{b}.len() {{")
    g.push_scope()
    g.declare(i, 'Int')
    g.w(f"  {b}[{i}] = {from_i(g, t, i)}")
    g.pop_scope()
    g.w("}")
    for _ in range(r.randrange(2, 6)):
        k = g.pick(['upd', 'upd', 'fill', 'sum', 'bytes', 'slice', 'swap', 'show', 'cse', 'copy', 'prefix'])
        j = g.fresh('i')
        isf = t in G.FLOATS
        if k == 'upd':
            g.w(f"for {j} in 0..{b}.len() {{")
            g.w(f"  {update_stmt(g, f'{b}[{j}]', t)}")
            g.w("}")
        elif k == 'cse':
            g.w(f"for {j} in 0..{b}.len() {{")
            e = f"{b}[{j}]"
            g.w(f"  {b}[{j}] = {e} * {e} + {e}" if isf else f"  {b}[{j}] = {e}.wrap_mul({e}).wrap_add({e})")
            g.w("}")
        elif k == 'prefix':
            g.w(f"for {j} in 1..{b}.len() {{")
            g.w(f"  {b}[{j}] = {b}[{j}] + {b}[{j} - 1]" if isf else f"  {b}[{j}] = {b}[{j}].wrap_add({b}[{j} - 1])")
            g.w("}")
        elif k == 'fill':
            g.w(f"{b}.fill({from_i(g, t, str(r.randrange(1, 9)))})" if False else f"{b}.fill({g.lit_of(t)})")
            g.w(f"{b}[{r.randrange(0, n)}] = {g.lit_of(t)}")
        elif k == 'sum':
            acc = g.fresh('acc')
            g.w(f"var {acc}: {t} = {g.lit_of(t)}")
            g.w(f"for {j} in 0..{b}.len() {{")
            g.w(f"  {acc} = {acc} + {b}[{j}] * 0.5" if isf else f"  {acc} = {acc}.wrap_add({b}[{j}])")
            g.w("}")
            g.w(f'print("{{{acc}}}")')
        elif k == 'bytes':
            g.w(f'print("{{{b}.to_bytes().show()}} {{{b}.to_bytes().len()}}")')
        elif k == 'slice':
            a = r.randrange(0, n)
            e = r.randrange(a, n + 1)
            g.w(f'print("{{{b}[{a}..{e}].len()}}")')
        elif k == 'swap':
            x, y = r.randrange(0, n), r.randrange(0, n)
            g.w(f"({b}[{x}], {b}[{y}]) = ({b}[{y}], {b}[{x}])")
        elif k == 'show':
            g.w(f"for {j} in 0..{b}.len() {{")
            g.w(f'  print("{{{b}[{j}]}}")')
            g.w("}")
        elif k == 'copy':
            c = g.fresh('cp')
            g.w(f"let {c} = {b}")
            g.w(f"{b}[0] = {g.lit_of(t)}")
            g.w(f'print("{{{c}[0]}} {{{b}[0]}}")')
    g.w(f'print("{{{b}.to_bytes().show()}}")')


def b_array(g):
    r = g.r
    t = g.pick(num_types(g) + ['Str', 'Bool'])
    n = g.pick([2, 3, 4, 8])
    a = g.fresh('ar')
    g.w(f"var {a}: Array[{t}, {n}] = Array.fill({g.lit_of(t)})")
    i = g.fresh('i')
    g.w(f"for {i} in 0..{n} {{")
    g.w(f"  {a}[{i}] = {from_i(g, t, i)}")
    g.w("}")
    c = g.fresh('cp')
    g.w(f"let {c} = {a}")
    for _ in range(r.randrange(1, 4)):
        j = g.fresh('i')
        k = g.pick(['upd', 'upd', 'idx', 'swap'])
        if k == 'upd':
            g.w(f"for {j} in 0..{n} {{")
            g.w(f"  {update_stmt(g, f'{a}[{j}]', t)}")
            g.w("}")
        elif k == 'idx':
            g.w(f"{a}[{r.randrange(0, n)}] = {a}[{r.randrange(0, n)}]")
        else:
            x, y = r.randrange(0, n), r.randrange(0, n)
            g.w(f"({a}[{x}], {a}[{y}]) = ({a}[{y}], {a}[{x}])")
    g.w(f'print("{{{a}.to_list().show()}} {{{c}.to_list().show()}} {{{a} == {c}}} {{{a}.len()}} {{{a}.get({n}).show()}} {{{a}.get(0).show()}}")')
    g.w(f"for x in {a} {{")
    g.w('  print("{x}")')
    g.w("}")
    # an array inside a struct inside a list: copies
    st = uid(g, 'Ar')
    g.defs.append(f"@derive(Eq, Show, Clone)\nstruct {st} {{\n  a: Array[{t}, {n}]\n  k: Int\n}}")
    s1 = g.fresh('as')
    g.w(f"var {s1} = {st} {{ a: {a}, k: 1 }}")
    g.w(f"var {s1}b = {s1}")
    g.w(f"{s1}b.a[0] = {a}[{n - 1}]")
    g.w(f"{s1}b.k += 1")
    g.w(f'print("{{{s1}.show()}} {{{s1}b.show()}} {{{s1} == {s1}b}}")')


def b_simd(g):
    g.feats.add('simd')
    r = g.r
    vt = g.pick(['F32x4', 'I32x4', 'F64x2', 'I64x2', 'U8x16'])
    lane = {'F32x4': 'F32', 'I32x4': 'I32', 'F64x2': 'Float', 'I64x2': 'Int', 'U8x16': 'U8'}[vt]
    nl = {'F32x4': 4, 'I32x4': 4, 'F64x2': 2, 'I64x2': 2, 'U8x16': 16}[vt]
    isf = lane in ('F32', 'Float')

    def lane_lit():
        if lane == 'F32':
            return g.pick(["1.5", "(-2.25)", "0.1", "3.0", "1e20", "0.0", "(-0.0)", "100.5"])
        if lane == 'Float':
            return g.pick(["1.5", "(-2.25)", "0.1", "3.0", "1e200", "0.0", "(-0.0)", "100.5"])
        return G.lit(lane, g.int_value(lane) if lane != 'I32' and lane != 'U8' and lane != 'Int' else max(G.tmin(lane) // 4, min(G.tmax(lane) // 4, g.int_value(lane))))
    a, b, c = g.fresh('va'), g.fresh('vb'), g.fresh('vc')
    bs = g.fresh('bs')
    g.w(f"let {bs}: Bytes = \"abcdefghijklmnopqrstuvwxyz\".to_bytes()")
    if vt == 'U8x16':
        g.w(f"let {a} = U8x16.load({bs}, {r.randrange(0, 11)})")
    else:
        g.w(f"let {a} = {vt}.of({', '.join(lane_lit() for _ in range(nl))})")
    g.w(f"let {b} = {vt}.splat({lane_lit()})")
    ops = ['add', 'sub', 'mul', 'min', 'max', 'sum', 'cmp', 'shuf', 'ext', 'ins', 'abs', 'sqrt', 'mask', 'tolist', 'list', 'buf']
    cur = a
    for _ in range(r.randrange(2, 6)):
        k = g.pick(ops)
        nv = g.fresh('v')
        if k in ('add', 'sub') and not isf:
            m = 'wrap_add' if k == 'add' else 'wrap_sub'
            g.w(f"let {nv} = {cur}.{m}({b})" if False else f"let {nv} = {cur} {'+' if k == 'add' else '-'} {b}" if isf else f"let {nv} = {cur}")
            if not isf:
                g.w(f'print("{{{cur}.to_list().show()}}")')
            cur = nv
        elif k in ('add', 'sub', 'mul') and isf:
            g.w(f"let {nv} = {cur} {dict(add='+', sub='-', mul='*')[k]} {b}")
            cur = nv
        elif k in ('min', 'max'):
            g.w(f"let {nv} = {cur}.{k}({b})")
            cur = nv
        elif k == 'sum':
            g.w(f'print("{{{cur}.sum()}}")' if (isf or lane in ('Int',)) else f'print("{{{cur}.to_list().len()}}")')
        elif k == 'cmp':
            op = g.pick(['cmp_eq', 'cmp_ne', 'cmp_lt', 'cmp_le', 'cmp_gt', 'cmp_ge'])
            g.w(f"let m{nv} = {cur}.{op}({b})")
            sel = f"{vt}.blend(m{nv}, {cur}, {b})" if isf else f"m{nv}.select({cur}, {b})"
            g.w(f'print("{{m{nv}.mask()}} {{{sel}.to_list().show()}}")')
        elif k == 'shuf' and vt != 'U8x16':
            idx = ', '.join(str(r.randrange(0, nl)) for _ in range(nl))
            g.w(f"let {nv} = {cur}.shuffle({idx})")
            cur = nv
        elif k == 'ext' and vt != 'U8x16':
            g.w(f'print("{{{cur}.extract({r.randrange(0, nl)})}} {{{cur}[{r.randrange(0, nl)}]}}")')
        elif k == 'ins' and vt != 'U8x16':
            g.w(f"let {nv} = {cur}.insert({r.randrange(0, nl)}, {lane_lit()})")
            cur = nv
        elif k == 'abs' and isf:
            g.w(f"let {nv} = {cur}.abs()")
            cur = nv
        elif k == 'sqrt' and isf:
            g.w(f"let {nv} = {cur}.abs().sqrt()")
            cur = nv
        elif k == 'mask':
            g.w(f'print("{{{cur}.any()}} {{{cur}.all()}}")' if False else f'print("{{{cur}.min_lane()}} {{{cur}.max_lane()}}")')
        elif k == 'tolist':
            g.w(f'print("{{{cur}.to_list().show()}}")')
        elif k == 'list' and vt in ('F32x4', 'I32x4', 'I64x2', 'F64x2'):
            xs = g.fresh('xs')
            g.w(f"var {xs}: List[{lane}] = [{', '.join(lane_lit() for _ in range(nl * 2))}]")
            g.w(f"let {nv} = {vt}.load({xs}, {r.randrange(0, nl + 1)})")
            g.w(f"{cur}.store(mut {xs}, {r.randrange(0, nl + 1)})")
            g.w(f'print("{{{xs}.show()}} {{{nv}.to_list().show()}}")')
        elif k == 'buf' and vt == 'F32x4':
            bf = g.fresh('bf')
            g.w(f"var {bf}: Buf[F32] = Buf.new(8)")
            g.w(f"{cur}.store_buf(mut {bf}, {r.randrange(0, 5)})")
            g.w(f'print("{{{bf}[0]}} {{{bf}[3]}} {{{F32x4_load(vt, bf, r)}}}")')
        elif k == 'buf' and vt == 'U8x16':
            g.w(f'print("{{{vt}.load({bs}, {r.randrange(0, 11)}).to_list().show()}}")')
    g.w(f'print("{{{cur}.to_list().show()}} {{{cur} == {a}}}")')


def F32x4_load(vt, bf, r):
    return f"{vt}.load_buf({bf}, {r.randrange(0, 5)}).to_list().show()"


def b_fixint(g):
    g.uses.add('std.fixint')
    r = g.r
    w = g.pick([1, 3, 4, 5, 7, 12, 24, 33, 48, 63, 65, 100, 128, 255, 256])
    sg = g.pick(['U', 'I'])
    ty = f"fixint.{sg}{w}"
    if sg == 'I' and w == 1:
        ty = "fixint.I2"
        w = 2
    x, y = g.fresh('fx'), g.fresh('fy')
    ie1, ie2 = g.iexp('Int', 2), g.iexp('Int', 2)
    g.w(f"let {x} = {ty}.wrap({ie1})")
    g.w(f"let {y} = {ty}.wrap({ie2})")
    g.w(f'print("{{{x}}} {{{y}}} {{{x}.hex()}} {{{y}.bin()}} {{{x}.raw()}} {{{x}.width()}} {{{x}.is_signed()}}")')
    for _ in range(r.randrange(2, 7)):
        k = g.pick(['add_wrap', 'sub_wrap', 'mul_wrap', 'neg_wrap', 'add_sat', 'sub_sat', 'mul_sat', 'add_checked', 'sub_checked', 'mul_checked', 'neg_checked',
                    'div_checked', 'rem_checked', 'div_wrap', 'cmp', 'minmax', 'abs_diff', 'ops'])
        if k in ('add_wrap', 'sub_wrap', 'mul_wrap', 'add_sat', 'sub_sat', 'mul_sat', 'div_wrap'):
            if k == 'div_wrap':
                g.w(f"if {y} != {ty}.zero() {{")
                g.w(f'  print("{{{x}.div_wrap({y})}}")')
                g.w("}")
            else:
                g.w(f'print("{{{x}.{k}({y})}}")')
        elif k == 'neg_wrap':
            g.w(f'print("{{{x}.neg_wrap()}}")')
        elif k in ('add_checked', 'sub_checked', 'mul_checked', 'div_checked', 'rem_checked'):
            g.w(f'print("{{{x}.{k}({y}).show()}}")')
        elif k == 'neg_checked':
            g.w(f'print("{{{x}.neg_checked().show()}}")')
        elif k == 'cmp':
            g.w(f'print("{{{x} < {y}}} {{{x} == {y}}} {{{x} >= {y}}}")')
        elif k == 'minmax':
            g.w(f'print("{{{x}.min({y})}} {{{x}.max({y})}}")')
        elif k == 'abs_diff':
            g.w(f'print("{{{x}.abs_diff({y})}}")')
        elif k == 'ops':
            g.w(f"let {x}2 = {x}.add_wrap({y}).mul_wrap({x})")
            g.w(f'print("{{{x}2}} {{{x}2.to_int_opt().show()}} {{{ty}.try_of({ie1}).show()}} {{{ty}.parse("{g.pick(["12", "-3", "0x1f", "0b101", "999999999999999999999"])}").show()}}")')


def b_tasks(g):
    g.uses.add('std.task')
    r = g.r
    f = uid(g, 'tk')
    k1, k2 = g.pick([3, 7, 31]), g.pick([5, 11])
    n = g.pick([3, 6, 12])
    g.defs.append(f"fn {f}(base: Int) -> Int !async {{\n  task.scope(|s| {{\n    let a = s.spawn(|| base.wrap_mul({k1}))\n    let b = s.spawn(|| base.wrap_add({k2}))\n    a.join().wrap_add(b.join())\n  }})\n}}")
    pf = uid(g, 'pipe')
    g.defs.append(f"fn {pf}(n: Int, bounded: Bool) -> Int !async {{\n  let ch = if bounded {{ task.channel_bounded(2) }} else {{ task.channel() }}\n  task.scope(|s| {{\n    s.spawn(|| {{\n      for i in 1..=n {{\n        ch.send(i.wrap_mul({k1}))\n      }}\n      ch.close()\n    }})\n    var sum = 0\n    loop {{\n      match ch.recv() {{\n        some(x) => sum = sum.wrap_mul(3).wrap_add(x)\n        none => break\n      }}\n    }}\n    sum\n  }})\n}}")
    sf = uid(g, 'shr')
    g.defs.append(f"fn {sf}(n: Int) -> Int !async {{\n  let c = Shared.new(0)\n  task.scope(|s| {{\n    for i in 0..n {{\n      s.spawn(|| c.update(|v| v.wrap_add(i * {k2})))\n    }}\n  }})\n  c.get()\n}}")
    af = uid(g, 'atm')
    g.defs.append(f"fn {af}(n: Int) -> Int !async {{\n  let a = Atomic.new(0)\n  task.scope(|s| {{\n    for i in 0..n {{\n      s.spawn(|| a.add(i + 1))\n    }}\n  }})\n  a.load()\n}}")
    g.w(f'print("{{{f}({g.iexp("Int", 1)} & 1023)}} {{{pf}({n}, false)}} {{{pf}({n}, true)}} {{{sf}({n})}} {{{af}({n})}}")')
    xs = g.fresh('xs')
    g.w(f"let {xs}: List[Int] = (0..{n * 5}).map(|x| x * {k1} % 17)")
    g.w(f'print("{{{xs}.par_map(|x| x.wrap_mul(x) + 1).show()}} {{{xs}.par_filter(|x| x % 2 == 0).show()}} {{{xs}.par_reduce(0, |a, b| a.wrap_add(b))}}")')
    g.w(f'print("{{task.parallel_map_range(0, {n * 3}, |i| i * i - {k2}).show()}} {{task.parallel_reduce_range(0, {n * 40}, 0, |acc, i| acc.wrap_add(i ^ {k1}), |a, b| a.wrap_add(b))}} {{task.parallel_find_first(0, 200, |i| i * i > {n * 100}).show()}}")')


TRAPS = []


def trap(f):
    TRAPS.append(f)
    return f


def _zero(g):
    z = g.fresh('z')
    g.w(f"let {z}: Int = {g.leaf('Int', True)}.wrap_sub({g.leaf('Int', True)})" if False else f"let {z}: Int = arg(0).len() - arg(0).len()")
    return z


@trap
def t_div0(g):
    z = _zero(g)
    t = g.pick([x for x in g.types if x in G.INTS])
    g.w(f'print("{{{g.leaf(t, True)} / {z}.to[{t}]()}}")')


@trap
def t_mod0(g):
    z = _zero(g)
    g.w(f'print("{{{g.leaf("Int", True)} % {z}}}")')


@trap
def t_minneg1(g):
    z = _zero(g)
    t = g.pick([x for x in g.types if x in G.INTS and G.signed(x)])
    g.w(f"let mn: {t} = {G.lit(t, G.tmin(t))}")
    g.w(f"let m1: {t} = ({z} - 1).to[{t}]()")
    g.w(f'print("{{mn {g.pick(["/", "%"])} m1}}")')


@trap
def t_overflow(g):
    z = _zero(g)
    t = g.pick([x for x in g.types if x in G.INTS])
    op = g.pick(['+', '-', '*'])
    hi, lo = G.tmax(t), G.tmin(t)
    a = {'+': hi, '-': lo, '*': hi}[op]
    g.w(f"let oa: {t} = {G.lit(t, a)}")
    g.w(f"let ob: {t} = ({z} + {2 if op == '*' else 1}).to[{t}]()")
    g.w(f'print("{{oa {op} ob}}")')


@trap
def t_neg(g):
    z = _zero(g)
    t = g.pick([x for x in g.types if x in G.INTS and G.signed(x)])
    g.w(f"let mn: {t} = {G.lit(t, G.tmin(t))}")
    g.w(f'print("{{{g.pick(["-mn", "abs(mn)" if t == "Int" else "-mn"])}}}")')


@trap
def t_index(g):
    z = _zero(g)
    kind = g.pick(['list', 'str', 'buf', 'slice', 'map', 'neg', 'strslice', 'remove', 'insert', 'array'])
    if kind == 'list':
        g.w(f'let tl = [1, 2, 3]\nprint("{{tl[{z} + 3]}}")')
    elif kind == 'neg':
        g.w(f'let tl = [1, 2, 3]\nprint("{{tl[{z} - 1]}}")')
    elif kind == 'str':
        g.w(f'let ts = "héé"\nprint("{{ts[{z} + 3..{z} + 4]}}")')
    elif kind == 'strslice':
        g.w(f'let ts = "héé"\nprint("{{ts[{z} + 2..{z} + 1]}}")')
    elif kind == 'buf':
        g.w(f'var tb: Buf[U8] = Buf.new(4)\nprint("{{tb[{z} + 4]}}")')
    elif kind == 'slice':
        g.w(f'let tl = [1, 2, 3]\nprint("{{tl[{z} + 1..{z} + 9].len()}}")')
    elif kind == 'map':
        g.w(f'var tm: Map[Int, Int] = Map.new()\ntm[1] = 2\nprint("{{tm[{z} + 5]}}")')
    elif kind == 'remove':
        g.w(f'var tl = [1, 2, 3]\ntl.remove({z} + 3)')
    elif kind == 'insert':
        g.w(f'var tl = [1, 2, 3]\ntl.insert({z} + 5, 1)')
    else:
        g.w(f'var ta: Array[Int, 3] = Array.fill(0)\nta[{z} + 3] = 1')


@trap
def t_unwrap(g):
    z = _zero(g)
    kind = g.pick(['none', 'expect', 'err', 'unwraperr', 'pop', 'first', 'parse', 'int'])
    if kind == 'none':
        g.w(f'let o: Opt[Int] = if {z} == 0 {{ none }} else {{ some(1) }}\nprint("{{o.unwrap()}}")')
    elif kind == 'expect':
        g.w(f'let o: Opt[Int] = if {z} == 0 {{ none }} else {{ some(1) }}\nprint("{{o.expect("need a value")}}")')
    elif kind == 'err':
        g.w(f'let o: Res[Int, Str] = if {z} == 0 {{ err("bad") }} else {{ ok(1) }}\nprint("{{o.unwrap()}}")')
    elif kind == 'unwraperr':
        g.w(f'let o: Res[Int, Str] = if {z} == 0 {{ ok(1) }} else {{ err("bad") }}\nprint("{{o.unwrap_err()}}")')
    elif kind == 'pop':
        g.w(f'var tl: List[Int] = []\nprint("{{tl.pop().unwrap()}}")')
    elif kind == 'first':
        g.w(f'let tl: List[Int] = []\nprint("{{tl.first().expect("empty")}}")')
    elif kind == 'parse':
        g.w(f'print("{{"x{{{z}}}".parse_int().unwrap()}}")')
    else:
        g.w(f'let ones = "1x"\nprint("{{ones.int()}}")')


@trap
def t_conv(g):
    z = _zero(g)
    kind = g.pick(['narrow', 'neg', 'u64', 'float', 'nan', 'inf'])
    if kind == 'narrow':
        t = g.pick(['U8', 'I8', 'I16', 'U16', 'I32', 'U32'])
        g.w(f'let big: Int = {G.tmax(t) + 1} + {z}\nprint("{{big.to[{t}]()}}")')
    elif kind == 'neg':
        t = g.pick(['U8', 'U16', 'U32', 'U64'])
        g.w(f'let neg: Int = {z} - 1\nprint("{{neg.to[{t}]()}}")')
    elif kind == 'u64':
        g.w(f'let big: U64 = 18446744073709551615 - ({z}).to[U64]()\nprint("{{big.to[Int]()}}")')
    elif kind == 'float':
        g.w(f'let f: Float = 9223372036854775808.0 + {z}.to[Float]()\nprint("{{f.to[Int]()}}")')
    elif kind == 'nan':
        g.w(f'let f: Float = 0.0 / {z}.to[Float]()\nprint("{{f.to[Int]()}}")')
    else:
        g.w(f'let f: Float = 1.0 / {z}.to[Float]()\nprint("{{f.to[U8]()}}")')


@trap
def t_shift(g):
    z = _zero(g)
    t = g.pick([x for x in g.types if x in G.INTS])
    amt = g.pick([f"{G.BITS[t]}", f"{G.BITS[t] + 5}", "-1"])
    g.w(f"let sx: {t} = {g.lit_of(t)}\nprint(\"{{sx {g.pick(['<<', '>>'])} ({z} + {amt})}}\")")


@trap
def t_misc(g):
    z = _zero(g)
    kind = g.pick(['char', 'assert', 'panic', 'pow', 'sqrt', 'deque', 'assertmsg', 'recur', 'repeat'])
    if kind == 'char':
        g.w(f'print("{{Char.from_code(1114112 + {z})}}")')
    elif kind == 'assert':
        g.w(f'assert {z} == 1')
    elif kind == 'assertmsg':
        g.w(f'assert {z} > 1, "z was {{{z}}}"')
    elif kind == 'panic':
        g.w(f'panic("boom {{{z}}}")')
    elif kind == 'pow':
        g.w(f'print("{{({z} + 10).pow(30)}}")')
    elif kind == 'sqrt':
        g.w(f'print("{{(-1.0 + {z}.to[Float]()).sqrt()}}")')
    elif kind == 'deque':
        g.w(f'var d: deque.Deque[Int] = deque.Deque.new()\nprint("{{d[{z}]}}")')
    elif kind == 'repeat':
        g.w(f'print("{{"ab".repeat({z} - 1)}}")')
    else:
        nm = uid(g, 'deep')
        g.defs.append(f"fn {nm}(n: Int) -> Int {{\n  if n < 0 {{\n    return 0\n  }}\n  {nm}(n + 1).wrap_add(1)\n}}")
        g.w(f'print("{{{nm}({z})}}")')


def b_trap(g):
    pre = g.chance(0.5)
    g.w('print("before trap")')
    g.pick(TRAPS)(g)
    g.w('print("after trap")')


@trap
def t_transient(g):
    """Overflows that the optimizer could reassociate away (`a + 1 - 1`), on known constants and on hidden values: the trap must stay."""
    t = g.pick([x for x in g.types if x in G.INTS])
    z = _zero(g)
    hi, lo = G.tmax(t), G.tmin(t)
    hidden = g.chance(0.5)
    def val(v):
        return f"({G.lit(t, v)}.wrap_add({z}.to[{t}]()))" if hidden and False else (f"(({G.lit(t, v)}) + ({z}).to[{t}]())" if hidden and v > lo else G.lit(t, v))
    kind = g.pick(['addsub', 'subadd', 'muldiv', 'negneg', 'mulneg', 'divneg', 'absmin', 'shifts', 'addaddsub', 'sumloop', 'mulloop'])
    x = g.fresh('tx')
    if kind == 'addsub':
        g.w(f"let {x}: {t} = {val(hi)}")
        g.w(f'print("{{{x} + 1 - 1}}")')
    elif kind == 'addaddsub':
        g.w(f"let {x}: {t} = {val(hi)}")
        g.w(f'print("{{{x} + 2 - 3}}")')
    elif kind == 'subadd':
        g.w(f"let {x}: {t} = {val(lo)}")
        g.w(f'print("{{{x} - 1 + 1}}")')
    elif kind == 'muldiv':
        g.w(f"let {x}: {t} = {val(hi // 2 + 1)}")
        g.w(f'print("{{{x} * 2 / 2}}")')
    elif kind == 'negneg' and G.signed(t):
        g.w(f"let {x}: {t} = {val(lo)}")
        g.w(f'print("{{-(-{x})}}")')
    elif kind == 'mulneg' and G.signed(t):
        g.w(f"let {x}: {t} = {val(lo)}")
        g.w(f'print("{{{x} * -1}}")')
    elif kind == 'divneg' and G.signed(t):
        g.w(f"let {x}: {t} = {val(lo)}")
        g.w(f'print("{{{x} / -1}}")')
    elif kind == 'absmin' and t == 'Int':
        g.w(f"let {x}: Int = {val(lo)}")
        g.w(f'print("{{abs({x})}}")')
    elif kind == 'shifts':
        g.w(f"let {x}: {t} = {G.lit(t, hi)}")
        g.w(f'print("{{({x} << 1) >> 1}} {{{x} << (({z}) + {G.BITS[t]})}}")')
    elif kind == 'sumloop':
        g.w(f"var {x}: {t} = {val(hi - 5)}")
        g.w(f"for i in 0..10 {{")
        g.w(f"  {x} += 1")
        g.w("}")
        g.w(f'print("{{{x}}}")')
    elif kind == 'mulloop':
        g.w(f"var {x}: {t} = 1")
        g.w(f"for i in 0..{G.BITS[t] + 2} {{")
        g.w(f"  {x} *= 2")
        g.w("}")
        g.w(f'print("{{{x}}}")')
    else:
        g.w(f"let {x}: {t} = {val(hi)}")
        g.w(f'print("{{{x} + 1}}")')


@trap
def t_oob_values(g):
    """Index and slice traps with extreme values: the message shows the value and the length."""
    z = _zero(g)
    big = g.pick(["9223372036854775807", "(-9223372036854775807 - 1)", "-1", "3", "4", "100000", "(-4294967296)"])
    kind = g.pick(['list', 'str', 'buf', 'bytes', 'array', 'deque', 'slice_list', 'slice_str', 'slice_bytes', 'slice_buf', 'set', 'swap', 'insert', 'remove', 'u8idx', 'listset'])
    ix = f"({big} + {z})"
    if kind == 'list':
        g.w(f'let tl = [1, 2, 3]\nprint("{{tl[{ix}]}}")')
    elif kind == 'str':
        g.w(f'let ts = "héé"\nprint("{{ts[{ix}..{ix}]}}")')
    elif kind == 'buf':
        g.w(f'var tb: Buf[I16] = Buf.new(3)\ntb[{ix}] = 5\nprint("{{tb[0]}}")')
    elif kind == 'bytes':
        g.w(f'let tb = "abc".to_bytes()\nprint("{{tb[{ix}]}}")')
    elif kind == 'array':
        g.w(f'var ta: Array[Float, 3] = Array.fill(1.5)\nprint("{{ta[{ix}]}}")')
    elif kind == 'deque':
        g.w(f'var d: deque.Deque[Int] = deque.Deque.new()\nd.push_back(1)\nprint("{{d[{ix}]}}")')
    elif kind == 'slice_list':
        g.w(f'let tl = [1, 2, 3]\nprint("{{tl[{ix}..{ix} + 1].len()}}")' if g.chance(0.5) else f'let tl = [1, 2, 3]\nprint("{{tl[0..{ix}].len()}}")')
    elif kind == 'slice_str':
        g.w(f'let ts = "héé"\nprint("{{ts[{g.pick(["0", "1"])}..{ix}]}}")')
    elif kind == 'slice_bytes':
        g.w(f'let tb = "abc".to_bytes()\nprint("{{tb[{g.pick(["0", "2"])}..{ix}].len()}}")')
    elif kind == 'slice_buf':
        g.w(f'var tb: Buf[U8] = Buf.new(4)\nprint("{{tb[1..{ix}].len()}}")')
    elif kind == 'set':
        g.w(f'var tl = [1, 2, 3]\ntl.set({ix}, 9)\nprint("{{tl.len()}}")')
    elif kind == 'swap':
        g.w(f'var tl = [1, 2, 3]\n(tl[{ix}], tl[0]) = (tl[0], tl[1])\nprint("{{tl.len()}}")')
    elif kind == 'insert':
        g.w(f'var tl = [1, 2, 3]\ntl.insert({ix}, 9)\nprint("{{tl.len()}}")')
    elif kind == 'remove':
        g.w(f'var tl = [1, 2, 3]\nlet gone = tl.remove({ix})\nprint("{{gone}}")')
    elif kind == 'u8idx':
        g.w(f'let tl = [1, 2, 3]\nlet k: U8 = ({z} + 200).to[U8]()\nprint("{{tl[k.to[Int]()]}}")')
    else:
        g.w(f'var tl = [1, 2, 3]\ntl[{ix}] += 1\nprint("{{tl.len()}}")')


@trap
def t_conv_values(g):
    """Conversions that do not fit, with values of every width in the message."""
    z = _zero(g)
    src = g.pick(['Int', 'I8', 'I16', 'I32', 'U8', 'U16', 'U32', 'U64'])
    dst = g.pick([t for t in ['I8', 'I16', 'I32', 'U8', 'U16', 'U32', 'U64', 'Int'] if t != src])
    cands = [v for v in [G.tmin(src), G.tmax(src), G.tmin(src) + 1, G.tmax(src) - 1, -1, 0, 255, 256, 65535, 65536, 2147483647, 2147483648, 4294967295, 4294967296, 9223372036854775807]
             if G.tmin(src) <= v <= G.tmax(src) and not (G.tmin(dst) <= v <= G.tmax(dst))]
    if not cands:
        cands = [G.tmax(src)] if G.tmax(src) > G.tmax(dst) else [G.tmin(src)]
    v = g.pick(cands)
    g.w(f"let cv: {src} = {G.lit(src, v)}")
    g.w(f"let zz: {src} = ({z}).to[{src}]()")
    g.w(f'print("{{(cv + zz).to[{dst}]()}}")' if v < G.tmax(src) else f'print("{{(cv.wrap_add(zz)).to[{dst}]()}}")')


@trap
def t_floatconv(g):
    z = _zero(g)
    dst = g.pick(['Int', 'I8', 'I16', 'I32', 'U8', 'U16', 'U32', 'U64'])
    f = g.pick(["1e30", "(-1e30)", "9223372036854775808.0", "(-9223372036854777856.0)", "300.5", "(-129.5)", "65536.0", "4294967296.0", "18446744073709551616.0", "(-1.5)", "0.0 / 0.0",
                "1.0 / 0.0", "(-1.0) / 0.0"])
    g.w(f"let fv: Float = {f} + {z}.to[Float]()")
    if f.startswith('0.0 / 0.0') or '/ 0.0' in f:
        g.w(f"let fv2: Float = {f}")
        g.w('print("{fv2.to[' + dst + ']()}")')
    else:
        g.w('print("{fv.to[' + dst + ']()}")')


@trap
def t_msgs(g):
    """Traps whose message holds text and values from the program."""
    z = _zero(g)
    kind = g.pick(['expect_res', 'expect_opt', 'assert_eq', 'assert_msg', 'panic_fmt', 'unwrap_err', 'map_key', 'strkey', 'chunks0', 'windows0', 'repeatneg', 'radix', 'fixedneg', 'bigdiv', 'fixint', 'simd', 'takeneg'])
    if kind == 'expect_res':
        g.w(f'let r: Res[Int, Str] = if {z} == 0 {{ err("bad é {{{z}}}") }} else {{ ok(1) }}\nprint("{{r.expect("the \\{{result\\}} of é")}}")')
    elif kind == 'expect_opt':
        g.w(f'let o: Opt[Int] = if {z} == 0 {{ none }} else {{ some(1) }}\nprint("{{o.expect("日本語 {{{z}}}")}}")')
    elif kind == 'assert_eq':
        g.w(f'let a = {z} + 3\nassert a == 4')
    elif kind == 'assert_msg':
        g.w(f'let a = {z} + 3\nassert a > 10, "a is {{a}} and {{a * 2}} é"')
    elif kind == 'panic_fmt':
        g.w(f'panic("x={{{z} + 1}} f={{(1.0 / 3.0)}} s={{"é".len()}} b={{{z} == 0}} l={{[1, 2]}}")')
    elif kind == 'unwrap_err':
        g.w(f'let r: Res[Int, Str] = if {z} == 0 {{ ok(5) }} else {{ err("x") }}\nprint("{{r.unwrap_err()}}")')
    elif kind == 'map_key':
        g.w(f'var m: Map[Int, Int] = Map.new()\nm[1] = 1\nprint("{{m[{z} - 7]}}")')
    elif kind == 'strkey':
        g.w(f'var m: Map[Str, Int] = Map.new()\nm["a"] = 1\nprint("{{m["é{{{z}}}"]}}")')
    elif kind == 'chunks0':
        g.w(f'print("{{[1, 2, 3].chunks({z}).len()}}")')
    elif kind == 'windows0':
        g.w(f'print("{{[1, 2, 3].windows({z}).len()}}")')
    elif kind == 'repeatneg':
        g.w(f'print("{{[1, 2].repeat({z} - 2).len()}}")' if False else f'print("{{"ab".repeat({z} - 2)}}")')
    elif kind == 'radix':
        g.w(f'print("{{(255).radix({z} + {g.pick([1, 37, 0, -2])})}}")')
    elif kind == 'fixedneg':
        g.w(f'print("{{(1.5).fixed({z} - 1)}}")')
    elif kind == 'bigdiv':
        g.w(f'let x = bigint.of(5 + {z})\nprint("{{x.divmod(bigint.of({z}))}}")')
    elif kind == 'fixint':
        g.w(f'print("{{fixint.U4.of(16 + {z})}}")')
        g.uses.add('std.fixint')
    elif kind == 'simd':
        g.feats.add('simd')
        g.w(f'let bs = "abc".to_bytes()\nprint("{{U8x16.load(bs, {z}).to_list().len()}}")')
    else:
        g.w(f'print("{{[1, 2, 3].take({z} - 1).len()}}")')
