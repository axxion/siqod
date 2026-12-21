"""Statements and feature blocks of the generator (gen.py has the expressions). See docs/fuzzing.md."""
import re
from gen import *  # noqa: F401,F403
import gen as G


class Prog(G.Gen):
    def __init__(self, seed, emi=False):
        super().__init__(seed)
        self.emi = emi
        self.name = f"p{seed}"
        self.defs = []
        self.loop = 0

    # ---- setup ---------------------------------------------------------------------------------------------------
    def setup(self):
        r = self.r
        ints = ['Int'] + r.sample([t for t in G.INTS if t != 'Int'], r.randrange(1, 5))
        self.types = ints[:]
        sw = self.swarm
        if self.chance(sw.p_float if sw else 0.7):
            self.types.append('Float')
        if self.chance(sw.p_f32 if sw else 0.4):
            self.types.append('F32')
        for t in self.types:
            for _ in range(r.randrange(2, 5)):
                n = self.fresh('c')
                self.w(f"let {n}: {t} = {self.lit_of(t)}")
                self.declare(n, t)
            for _ in range(2):
                n = self.fresh('m')
                self.w(f"var {n}: {t} = {self.lit_of(t)}")
                self.declare(n, t, True)
        for _ in range(2):
            n = self.fresh('s')
            self.w(f"var {n}: Str = {self.str_lit()}")
            self.declare(n, 'Str', True)
            n = self.fresh('c')
            self.w(f"let {n}: Str = {self.str_lit()}")
            self.declare(n, 'Str')
        n = self.fresh('b')
        self.w(f"var {n}: Bool = {self.pick(['true', 'false'])}")
        self.declare(n, 'Bool', True)
        if 'Float' in self.types:
            for nm, e in (("nan", "0.0 / 0.0"), ("inf", "1.0 / 0.0"), ("ninf", "-1.0 / 0.0")):
                n = self.fresh(nm)
                self.w(f"let {n}: Float = {e}")
                self.declare(n, 'Float')
        if 'F32' in self.types:
            for e in ("F32.from_bits(2143289344)", "F32.from_bits(2139095040)", "F32.from_bits(4286578688)", "F32.from_bits(1)", "F32.from_bits(2147483648)"):
                n = self.fresh('f')
                self.w(f"let {n}: F32 = {e}")
                self.declare(n, 'F32')

    # ---- statements ----------------------------------------------------------------------------------------------
    def show_stmt(self, t=None):
        t = t or self.pick(self.types + ['Bool', 'Str'])
        e = self.expr_of(t, 2)
        if t in G.INTS and t != 'Int' and re.fullmatch(r'\(?-?\d+\)?', e):   # a bare literal in `{}` is an Int: name its type
            n = self.fresh('t')
            self.w(f"let {n}: {t} = {e}")
            e = n
        self.w(f'print("{{{e}}}")')

    def block(self, n, d, in_loop=False):
        self.push_scope()
        self.ind += 1
        for _ in range(n):
            self.stmt(d)
        self.ind -= 1
        self.pop_scope()

    def stmt(self, d):
        r = self.r
        k = self.pick(['let', 'let', 'var', 'assign', 'assign', 'compound', 'print', 'print', 'if', 'for', 'while', 'match', 'strapp', 'shadow'] if d > 0 else
                      ['let', 'var', 'assign', 'compound', 'print', 'print', 'strapp', 'shadow'])
        if k in ('let', 'var'):
            t = self.pick(self.types + ['Bool', 'Str'])
            n = self.fresh('v')
            e = self.expr_of(t, 3)
            self.w(f"{k} {n}: {t} = {e}")
            self.declare(n, t, k == 'var')
            if self.policy is not None and k == 'let':
                self.policy.record_subexpr(t, n)
        elif k == 'shadow':
            # a new binding of a name of this scope, of the same type and the same mutability, made from the old one
            here = [(n, ty, m) for n, (ty, m) in self.scopes[-1].items() if ty in self.types or ty in ('Bool', 'Str')]
            if not here or (self.swarm is None and self.chance(0.5)):
                return
            n, t, m = self.pick(here)
            e = self.expr_of(t, 3)
            self.w(f"{'var' if m else 'let'} {n}: {t} = {e}")
        elif k == 'assign':
            t = self.pick(self.types + ['Bool', 'Str'])
            vs = self.vars_of(t, True)
            if vs:
                v = self.pick(vs)
                self.w(f"{v} = {self.expr_of(t, 3)}")
                if t == 'Str':   # a string may not grow without bound inside a loop
                    self.w(f"if {v}.len() > 40 {{")
                    self.w(f"  {v} = {v}[0..20]")
                    self.w("}")
        elif k == 'compound':
            t = self.pick(self.types)
            vs = self.vars_of(t, True)
            if not vs:
                return
            v = self.pick(vs)
            if t in G.FLOATS:
                op = self.pick(['+=', '-=', '*=', '/='])
                self.w(f"{v} {op} {self.fexp(t, 2)}")
            else:
                m = self.pick(['add', 'sub', 'mulsmall', 'divlit', 'modlit'])
                lo, hi = G.tmin(t), G.tmax(t)
                if m == 'add':
                    c = self.pick([1, 3, 5, 100])
                    self.w(f"if {v} <= {hi - c} {{")
                    self.w(f"  {v} += {c}")
                    self.w("}")
                elif m == 'sub':
                    c = self.pick([1, 3, 5, 100])
                    self.w(f"if {v} >= {G.lit(t, lo + c)} {{")
                    self.w(f"  {v} -= {c}")
                    self.w("}")
                elif m == 'mulsmall':
                    c = self.pick([2, 3, 7])
                    self.w(f"if {v} <= {hi // c} and {v} >= {G.lit(t, lo // c + 1 if lo else 0)} {{")
                    self.w(f"  {v} *= {c}")
                    self.w("}")
                elif m == 'divlit':
                    self.w(f"{v} /= {self.pick([2, 3, 7, 10, 16])}")
                else:
                    self.w(f"{v} %= {self.pick([2, 3, 7, 10, 16, 100])}")
        elif k == 'strapp':
            vs = self.vars_of('Str', True)
            if vs:
                v = self.pick(vs)
                if self.chance(0.5):
                    self.w(f"{v} += {self.sexp(2)}")
                else:
                    self.w(f"{v} = {v} + {self.sexp(2)}")
                self.w(f"if {v}.len() > 40 {{")
                self.w(f"  {v} = {v}[0..20]")
                self.w("}")
        elif k == 'print':
            self.show_stmt()
        elif k == 'if':
            self.w(f"if {self.bexp(2)} {{")
            self.block(r.randrange(1, 4), d - 1)
            if self.chance(0.6):
                self.w("} else {")
                self.block(r.randrange(1, 4), d - 1)
            self.w("}")
        elif k == 'for':
            i = self.fresh('i')
            hi = self.pick([0, 1, 2, 3, 5, 8, 13])
            self.w(f"for {i} in 0..{self.pick(['', '='])}{hi} {{")
            self.push_scope()
            self.declare(i, 'Int')
            self.ind += 1
            self.loop += 1
            for _ in range(r.randrange(1, 5)):
                self.stmt(d - 1)
            if self.chance(0.3):
                self.w(f"if {self.bexp(1)} {{")
                self.w(f"  {self.pick(['break', 'continue'])}")
                self.w("}")
            self.loop -= 1
            self.ind -= 1
            self.pop_scope()
            self.w("}")
        elif k == 'while':
            c = self.fresh('w')
            self.w(f"var {c} = 0")
            self.w(f"while {c} < {self.pick([1, 3, 6, 10])} {{")
            self.push_scope()
            self.declare(c, 'Int')
            self.ind += 1
            self.w(f"{c} += 1")
            self.loop += 1
            for _ in range(r.randrange(1, 4)):
                self.stmt(d - 1)
            if self.chance(0.3):
                self.w(f"if {self.bexp(1)} {{")
                self.w(f"  {self.pick(['break', 'continue'])}")
                self.w("}")
            self.loop -= 1
            self.ind -= 1
            self.pop_scope()
            self.w("}")
        elif k == 'match':
            t = self.pick([x for x in self.types if x in G.INTS])
            pol = self.policy
            if pol is not None and pol.r.random() < 0.35:
                mk = pol.r.choice(['const_scrut', 'all_default', 'prune_default'])
                if mk == 'const_scrut':
                    v0 = pol.r.choice([0, 1, 2, 3, 4])
                    n = self.fresh('k')
                    self.w(f"let {n}: {t} = {G.lit(t, v0)}")
                    self.w(f"match {n} {{")
                    for v in [0, 1, 2, 3]:
                        self.w(f"  {v} => print(\"mc{v}\")")
                    self.w("  _ => print(\"mc_\")")
                    self.w("}")
                    return
                if mk == 'all_default':
                    e = self.iexp(t, 1, True)
                    res = self.fresh('ms')
                    self.w(f"let {res}: Int = match {e} {{")
                    for v in [0, 1, 2, 3]:
                        self.w(f"  {v} => 7")
                    self.w("  _ => 7")
                    self.w("}")
                    self.w(f"print(\"{{{res}}}\")")
                    return
                if mk == 'prune_default':
                    e = self.iexp(t, 1, True)
                    res = self.fresh('ms')
                    self.w(f"let {res}: Int = match {e} {{")
                    self.w("  0 => 10")
                    self.w("  1 => 7")
                    self.w("  2 => 20")
                    self.w("  3 => 7")
                    self.w("  _ => 7")
                    self.w("}")
                    self.w(f"print(\"{{{res}}}\")")
                    return
            e = self.iexp(t, 2, True)
            self.w(f"match {e} {{")
            vals = sorted(set(v for v in (self.int_value(t) for _ in range(3)) if v != -(1 << 63)))
            for v in vals:
                self.w(f"  {G.lit(t, v) if v >= 0 else v} => print(\"m{v}\")")
            if self.chance(0.5):
                self.w(f"  x if x > {G.lit(t, 5)} => print(\"gt5\")")
            self.w("  _ => print(\"other\")")
            self.w("}")

    def pick_block(self):
        """One feature block: from the fixed list, or (swarm) with the weights of this seed's profile (`swarm.py`)."""
        bs = chosen_blocks()
        sw = self.swarm
        if sw is None:
            return self.pick(bs)
        base = {}
        for b in bs:
            base[b.__name__] = base.get(b.__name__, 0) + 1
        names = list(base)
        ws = [sw.block_weight(n, base[n]) for n in names]
        if not any(ws):
            return self.pick(bs)
        want = self.r.choices(names, ws)[0]
        return next(b for b in bs if b.__name__ == want)

    def dead_code(self):
        """EMI: a block that never runs (the seed's text is shorter than 40 characters), made from the other random stream."""
        main_r, self.r = self.r, self.emi_r
        try:
            self.w('if arg(0).len() > 40 {')
            self.block(self.r.randrange(1, 5), 2)
            self.w('}')
        finally:
            self.r = main_r

    # ---- the end: print the whole state --------------------------------------------------------------------------
    def dump(self):
        for idx, (n, (t, m)) in enumerate(list(self.scopes[0].items())):
            if t in G.FLOATS or t in G.INTS or t in ('Bool', 'Str'):
                if n.startswith('c') and self.chance(0.5):
                    continue
                self.w(f'print("d{idx}={{{n}}}")')

    # ---- the whole program ---------------------------------------------------------------------------------------
    def build(self):
        self.setup()
        for _ in range(self.swarm.n_blocks if self.swarm else self.r.randrange(2, 5)):
            kind = self.pick_block()
            kind(self)
            if self.emi and self.emi_r.random() < 0.6:
                self.dead_code()
        if self.policy is not None and (self.policy.resample or self.policy.consttree or self.policy.opctx):
            for _ in range(self.policy.extra_stmts):
                self.stmt(2)
            if self.policy.r.random() < self.policy.p_extra_stmt:
                # List sum loop (`for i in 0..xs.len() { acc += xs[i] }`): feeds `sum_loop` and `unchecked_indexing`.
                xs = self.fresh('sxs')
                acc = self.fresh('sum')
                idx = self.fresh('si')
                ln = self.policy.r.choice([8, 16, 24])
                self.w(f"var {xs}: List[Int] = []")
                self.w(f"for {idx} in 0..{ln} {{")
                self.w(f"  {xs}.push(({idx} * 3 + 1) & 127)")
                self.w("}")
                self.w(f"var {acc}: Int = 0")
                idx2 = self.fresh('si')
                self.w(f"for {idx2} in 0..{xs}.len() {{")
                self.w(f"  {acc} += {xs}[{idx2}]")
                self.w("}")
                self.w(f'print("sum={{{acc}}}")')
            if self.policy.r.random() < self.policy.p_extra_stmt * 0.5:
                # Non-inlined higher-order helper called with a small closure: feeds `specialize`.
                hfn = f"sp{self.seed}_{self.fresh('f')}"
                self.defs.append(
                    f"fn {hfn}(n: Int, f: |Int| -> Int) -> Int {{\n"
                    f"  var acc: Int = 0\n"
                    f"  for i in 0..n {{\n"
                    f"    let a = f(i)\n"
                    f"    let b = f(i + 1)\n"
                    f"    let c = f(i + 2)\n"
                    f"    if a > b {{\n"
                    f"      acc = acc.wrap_add(a ^ c)\n"
                    f"    }} else {{\n"
                    f"      acc = acc.wrap_add(b ^ c)\n"
                    f"    }}\n"
                    f"  }}\n"
                    f"  acc\n"
                    f"}}\n"
                )
                k1 = self.policy.r.choice([1, 3, 5, 7])
                r1 = self.fresh('sr')
                r2 = self.fresh('sr')
                self.w(f"let {r1}: Int = {hfn}(12, |x| x.wrap_mul({k1}).wrap_add(1))")
                self.w(f"let {r2}: Int = {hfn}(12, |x| x ^ {k1})")
                self.w(f'print("sp={{{r1}}}:{{{r2}}}")')
        self.dump()
        if self.chance(0.12):
            self.feats.add('trap')
            feat2.b_trap(self)
        body = "\n".join(self.lines)
        return self.defs, f"fn {self.name}() {{\n{body}\n}}\n"



def walk_idx(g, n, i, k=None):
    """An index expression into a list of length n (a literal) from the loop variable i, always in range."""
    r = g.r
    c = g.pick(['i', 'i', 'rev', 'shift', 'mul', 'const', 'mid'])
    if c == 'i':
        return i
    if c == 'rev':
        return f"{n - 1} - {i} % {n}"
    if c == 'shift':
        return f"({i} + {r.randrange(1, 5)}) % {n}"
    if c == 'mul':
        return f"({i} * {r.choice([2, 3, 5, 7])}) % {n}"
    if c == 'const':
        return str(r.randrange(0, n))
    return f"{n // 2}"


def elem_term(g, t, xs, i, n):
    if g.chance(0.7):
        return f"{xs}[{walk_idx(g, n, i)}]"
    return g.leaf(t, True)


def elem_expr(g, t, xs, i, n):
    a = elem_term(g, t, xs, i, n)
    b = elem_term(g, t, xs, i, n)
    c = elem_term(g, t, xs, i, n)
    if t in G.FLOATS:
        op1, op2 = g.pick(['+', '-', '*', '/']), g.pick(['+', '-', '*'])
        form = g.pick([f"{a} {op1} {b}", f"{a} {op1} {b} {op2} {c}", f"({a} {op1} {b}) {op2} ({a} {op2} {c})", f"{a}.max({b}) - {c}", f"{a} * {b} + {c}",
                       f"{a} + {a} * {b}"])
        return form
    m = g.pick(['wrap_add', 'wrap_sub', 'wrap_mul'])
    form = g.pick([f"{a}.{m}({b})", f"{a}.{m}({b}).{g.pick(['wrap_add', 'wrap_sub'])}({c})", f"({a} ^ {b})", f"({a} & {b}) | {c}", f"{a}.{m}({a})",
                   f"(if {a} < {b} {{ {a} }} else {{ {b} }})", f"{a}.rotate_left(3) ^ {b}"])
    return form


def b_list(g):
    r = g.r
    t = g.pick(g.types)
    xs = g.fresh('xs')
    n = g.pick([2, 3, 4, 5, 8, 13, 16, 33])
    i = g.fresh('i')
    g.w(f"var {xs}: List[{t}] = []")
    g.w(f"for {i} in 0..{n} {{")
    g.push_scope()
    g.declare(i, 'Int')
    g.ind += 1
    g.w(f"{xs}.push({g.expr_of(t, 2)})")
    g.ind -= 1
    g.pop_scope()
    g.w("}")
    for _ in range(r.randrange(2, 6)):
        k = g.pick(['elem', 'elem', 'elem', 'prefix', 'swap', 'reduce', 'show', 'struct', 'cse', 'cond', 'sortrev', 'slices', 'maps', 'copy', 'ptr'])
        j = g.fresh('i')
        if k == 'elem':
            g.w(f"for {j} in 0..{xs}.len() {{")
            g.push_scope()
            g.declare(j, 'Int')
            g.ind += 1
            g.w(f"{xs}[{j}] = {elem_expr(g, t, xs, j, n)}")
            g.ind -= 1
            g.pop_scope()
            g.w("}")
        elif k == 'cse':
            g.w(f"for {j} in 0..{n} {{")
            g.ind += 1
            e = f"{xs}[{j}]"
            if t in G.FLOATS:
                g.w(f"{xs}[{j}] = {e} * {e} + {e}")
                g.w(f"{xs}[{j}] += {e}")
            else:
                g.w(f"{xs}[{j}] = {e}.wrap_mul({e}).wrap_add({e})")
                g.w(f"{xs}[{j}] = {xs}[{j}] ^ {e}")
            g.ind -= 1
            g.w("}")
        elif k == 'prefix':
            g.w(f"for {j} in 1..{xs}.len() {{")
            g.ind += 1
            if t in G.FLOATS:
                g.w(f"{xs}[{j}] += {xs}[{j} - 1]")
            else:
                g.w(f"{xs}[{j}] = {xs}[{j}].wrap_add({xs}[{j} - 1])")
            g.ind -= 1
            g.w("}")
        elif k == 'swap':
            a, b = r.randrange(0, n), r.randrange(0, n)
            g.w(f"({xs}[{a}], {xs}[{b}]) = ({xs}[{b}], {xs}[{a}])")
        elif k == 'reduce':
            acc = g.fresh('acc')
            g.w(f"var {acc}: {t} = {g.lit_of(t)}")
            g.w(f"for {j} in 0..{xs}.len() {{")
            g.ind += 1
            if t in G.FLOATS:
                g.w(f"{acc} = {acc} {g.pick(['+', '-'])} {xs}[{j}] * {g.pick(['0.5', '2.0', '1.5'])}")
            else:
                g.w(f"{acc} = {acc}.wrap_mul({g.pick(['31', '3', '7'])}).wrap_add({xs}[{j}])")
            g.ind -= 1
            g.w("}")
            g.w(f'print("{acc}={{{acc}}}")')
        elif k == 'show':
            g.w(f'print("{{{xs}.show()}}")')
        elif k == 'struct':
            m = g.pick(['first', 'last', 'len', 'min', 'max', 'sorted', 'reversed', 'unique', 'take', 'drop', 'sum', 'pop', 'enum', 'contains', 'index_of', 'sort'])
            if m in ('first', 'last', 'min', 'max', 'pop'):
                g.w(f'print("{{{xs}.{m}().show()}}")')
                if m == 'pop':
                    g.w(f"{xs}.push({xs}[0])")
            elif m == 'len':
                g.w(f'print("{{{xs}.len()}}")')
            elif m in ('sorted', 'reversed', 'unique'):
                g.w(f'print("{{{xs}.{m}().show()}}")')
            elif m in ('take', 'drop'):
                g.w(f'print("{{{xs}.{m}({r.randrange(0, n + 1)}).show()}}")')
            elif m == 'sum':
                if t in G.FLOATS or t == 'Int':
                    g.w(f'print("{{{xs}.map(|x| x).fold({g.lit_of(t) if t in G.FLOATS else "0"}, |a, x| a + x) > {g.lit_of(t) if t in G.FLOATS else "0"}}}")' if False else f'print("{{{xs}.len()}}")')
            elif m == 'enum':
                g.w(f'print("{{{xs}.enumerate().show()}}")')
            elif m == 'contains':
                g.w(f'print("{{{xs}.contains({xs}[{r.randrange(0, n)}])}}")') if g.chance(0.8) else None
            elif m == 'index_of':
                g.w(f'print("{{{xs}.index_of({xs}[{r.randrange(0, n)}]).show()}}")')
            elif m == 'sort':
                g.w(f"{xs}.sort()")
        elif k == 'cond':
            g.w(f"for {j} in 0..{xs}.len() {{")
            g.push_scope()
            g.declare(j, 'Int')
            g.ind += 1
            g.w(f"if {j} % {r.choice([2, 3])} == 0 {{")
            g.w(f"  {xs}[{j}] = {elem_expr(g, t, xs, j, n)}")
            g.w("} else {")
            g.w(f"  {xs}[{j}] = {elem_expr(g, t, xs, j, n)}")
            g.w("}")
            g.ind -= 1
            g.pop_scope()
            g.w("}")
        elif k == 'sortrev':
            g.w(f"{xs}.{g.pick(['sort', 'reverse'])}()")
        elif k == 'slices':
            a = r.randrange(0, n)
            b = r.randrange(a, n + 1)
            g.w(f'print("{{{xs}[{a}..{b}].show()}}")')
            g.w(f"{xs}.push({xs}[{r.randrange(0, n)}])")
        elif k == 'maps':
            e = g.pick(['x', 'x', 'x'])
            if t in G.FLOATS:
                g.w(f'print("{{{xs}.map(|x| x * 2.0 - 1.0).show()}}")')
                g.w(f'print("{{{xs}.filter(|x| x > 0.5).len()}}")')
            else:
                g.w(f'print("{{{xs}.map(|x| x.wrap_mul(3)).show()}}")')
                g.w(f'print("{{{xs}.filter(|x| x > {g.lit_of(t)}).len()}}")')
        elif k == 'copy':
            c = g.fresh('cp')
            g.w(f"let {c} = {xs}")
            g.w(f"{xs}[{r.randrange(0, n)}] = {xs}[{r.randrange(0, n)}]")
            g.w(f"{xs}.push({xs}[0])")
            g.w(f'print("{{{c}.len()}} {{{xs}.len()}} {{{c} == {xs}}}")')
        elif k == 'ptr':
            g.w(f"{xs}.insert(0, {g.lit_of(t)})")
            g.w(f"{xs}.remove({xs}.len() - 1)")
    g.w(f'print("{{{xs}.show()}}")')

def b_arith(g):
    # now and then a long one: many values alive at once (registers run out, values are spilled)
    n = g.r.randrange(6, 14) if g.chance(0.8) else g.r.randrange(30, 60)
    for _ in range(n):
        g.stmt(2)


import feat
import feat2
import feat3
import feat4
import feat5
import feat6

BLOCKS = [b_arith, b_list, b_list, feat.b_struct, feat.b_struct, feat.b_enum, feat.b_optres, feat.b_closure, feat.b_pair, feat.b_recur, feat.b_str, feat.b_str,
          feat.b_coll, feat.b_generic, feat.b_cow, feat.b_float, feat.b_bits, feat2.b_buf, feat2.b_array, feat2.b_simd, feat2.b_fixint, feat2.b_tasks, feat3.b_calls, feat3.b_calls, feat3.b_loops, feat3.b_loops, feat3.b_alias, feat3.b_alias, feat3.b_alias, feat4.b_laws_int, feat4.b_laws_float, feat4.b_laws_str, feat4.b_laws_list, feat4.b_model, feat4.b_comptime, feat4.b_chars, feat4.b_builtins, feat4.b_lib, feat4.b_lib, feat4.b_constgen, feat4.b_closure2, feat4.b_floatkeys, feat4.b_parse, feat5.b_own, feat5.b_iter, feat5.b_enum2, feat5.b_layout, feat6.b_pipe, feat6.b_pipe, feat6.b_unroll, feat6.b_unroll, feat6.b_unroll]


def chosen_blocks():
    """BLOCKS, or only the blocks named in SIQ_FUZZ_BLOCKS (`b_constgen,b_alias`): for a run aimed at one feature."""
    import os
    want = os.environ.get('SIQ_FUZZ_BLOCKS')
    if not want:
        return BLOCKS
    names = set(want.split(','))
    sel = [b for b in BLOCKS if b.__name__ in names]
    return sel or BLOCKS


def build_program(seed, emi=False):
    """(items, function text, features, uses) of the program of this seed."""
    g = Prog(seed, emi)
    defs, fn = g.build()
    if emi:
        fn = reorder(fn, g.emi_r)
    return defs, fn, g.feats, g.uses


def reorder(fn, rnd):
    """EMI: swap neighbouring one-line declarations that do not mention each other's names."""
    import re
    ls = fn.split('\n')
    decl = re.compile(r'^  (?:let|var) (\w+)\b')
    i = 0
    while i + 1 < len(ls):
        a, b = decl.match(ls[i]), decl.match(ls[i + 1])
        if a and b and not ls[i].endswith('{') and not ls[i + 1].endswith('{') and rnd.random() < 0.5:
            na, nb = a.group(1), b.group(1)
            if not re.search(r'\b' + na + r'\b', ls[i + 1]) and not re.search(r'\b' + nb + r'\b', ls[i]):
                ls[i], ls[i + 1] = ls[i + 1], ls[i]
                i += 1
        i += 1
    return '\n'.join(ls)


def build_file(seed, count, emi=False, skip=(), post=None):
    """The text of one file with the programs of the seeds seed .. seed+count-1. A program with a feature named in `skip`
    (`simd` for wasm) is left out: its `#seed` line is still printed, with nothing after it. `post(seed, defs, fn)` may change
    the items and the function of a program (the second pass of `contracts.py` adds clauses)."""
    defs = []
    fns = []
    uses = set()
    for s in range(seed, seed + count):
        d, f, feats, u = build_program(s, emi)
        if post:
            d, f = post(s, d, f)
        if feats & set(skip):
            fns.append((s, None))
            continue
        defs.extend(d)
        uses |= u
        fns.append((s, f))
    out = "".join(f"use {u}\n" for u in sorted(uses)) + "\n".join(defs) + "\n" + "\n".join(f for _, f in fns if f)
    out += "fn run(k: Int) {\n"
    for s, f in fns:
        if f:
            out += f"  if k == {s} {{\n    p{s}()\n  }}\n"
    out += "}\n"
    out += f"fn main() {{\n  var k = arg(0).int_or({seed})\n  while k < {seed + count} {{\n    print(\"#{{k}}\")\n    run(k)\n    k += 1\n  }}\n}}\n"
    return out


def features(seed):
    """The feature tags of the program of this seed ('simd', 'trap', ...)."""
    return build_program(seed)[2]
