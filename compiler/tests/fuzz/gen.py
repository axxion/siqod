#!/usr/bin/env python3
"""Random Siqod program generator for differential testing (see docs/fuzzing.md).

    python gen.py SEED [COUNT] [-o FILE]

writes ONE file holding the programs of seeds SEED .. SEED+COUNT-1 (default 1). Each program is a function `p<seed>`;
`main` runs them one after another and prints `#<seed>` before each, so a trap of one program ends the run and the driver
starts again after it (`siq run FILE -- <first seed>`; a native executable takes the same argument).

Every program is valid and terminates (loop trip counts and recursion depths are literals), is deterministic (no time, no
I/O but `print`) and prints everything it computes. Operations that trap are written guarded (`if b != 0 and b != -1`)
except in the few programs that end in a deliberate trap, so a trap is a rare event with a known place.
Python's `random.Random(seed)` makes a seed the same program on every machine with the same Python minor version.
"""
import random
import sys

import policy
import swarm

INTS = ['Int', 'I8', 'I16', 'I32', 'I64', 'U8', 'U16', 'U32', 'U64']
FLOATS = ['Float', 'F32']
BITS = {'Int': 64, 'I64': 64, 'I8': 8, 'I16': 16, 'I32': 32, 'U8': 8, 'U16': 16, 'U32': 32, 'U64': 64}


def signed(t):
    return not t.startswith('U')


def tmin(t):
    return -(1 << (BITS[t] - 1)) if signed(t) else 0


def tmax(t):
    return (1 << (BITS[t] - 1)) - 1 if signed(t) else (1 << BITS[t]) - 1


def lit(t, v):
    """The source text of the value v as a literal of integer type t."""
    if v == -(1 << 63):
        return "(-9223372036854775807 - 1)"
    if v < 0:
        return f"({v})"
    return str(v)


FLOAT_LITS = ["0.0", "-0.0", "1.0", "-1.0", "0.5", "-1.5", "2.5", "3.14159", "1e10", "1e-10", "123456789.0", "0.1", "0.7",
              "255.5", "65535.9", "-128.5", "100.0", "0.3333333333333333", "1e15", "4503599627370497.0", "-2.75"]
FLOAT_BIG = ["9007199254740993.0", "9223372036854775807.0", "9.3e18", "-9.3e18", "1.7976931348623157e308", "-1.7976931348623157e308",
             "4.9e-324", "2.2250738585072014e-308", "1e300", "1e-300", "18446744073709551615.0", "4294967296.5", "2147483647.5"]
F32_BIG = ["16777217.0", "3.4028235e38", "-3.4028235e38", "1e-45", "1.1754944e-38", "4294967296.0", "2147483648.0", "1e30", "1e-30"]
WORDS = ["", "a", "ab", "xyz", "Hello", "  pad ", "é日本", "q,r,s", "one two", "ZzZ", "ñandú", "😀x", "line\\nbreak", "tab\\there", "123", "-45",
         "0x1f", "3.5", "aaa", "ab ab ab", "ÀÉÎ", " ", "a,b,,c", "9223372036854775807", "-9223372036854775808", "+7", "1e3"]
EDGE_SHIFT = [0, 1, 7, 8, 15, 16, 31, 32, 63]
DIVISORS = [2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 16, 25, 60, 64, 100, 127, 128, 255, 256, 641, 1000, 4096, 65535, 65536, 65537, 1000000007,
            2147483647, 2147483648, 4294967295, 4294967296, 4294967297, 1 << 62, (1 << 63) - 1]


class Gen:
    def __init__(self, seed, allow_trap=True):
        self.seed = seed
        self.r = random.Random(seed)
        self.tag = f"{seed}"
        self.lines = []
        self.ind = 1
        self.scopes = [{}]
        self.n = 0
        self.defs = []
        self.types = ['Int']
        self.trap = False
        self.allow_trap = allow_trap
        self.loop_depth = 0
        self.in_loop_var = []
        self.emi = False
        self.feats = set()
        self.uses = set()
        self.emi_r = random.Random(seed ^ 0x5EED)
        self.swarm = swarm.profile(seed)     # the feature mask and weights of this seed (None: the fixed distribution)
        self.policy = policy.load(seed)      # generation policy (None: original behavior, byte-identical)

    # ---- plumbing ------------------------------------------------------------------------------------------------
    def fresh(self, p='v'):
        self.n += 1
        return f"{p}{self.n}"

    def w(self, line):
        self.lines.append('  ' * self.ind + line)

    def declare(self, name, ty, mut=False):
        self.scopes[-1][name] = (ty, mut)

    def push_scope(self):
        self.scopes.append({})

    def pop_scope(self):
        self.scopes.pop()

    def vars_of(self, ty, mut_only=False):
        out = []
        for sc in self.scopes:
            for n, (t, m) in sc.items():
                if t == ty and (m or not mut_only):
                    out.append(n)
        return out

    def chance(self, p):
        return self.r.random() < p

    def pick(self, xs):
        sw = self.swarm
        if sw is not None:
            ws = sw.weights_of(xs)
            if ws is not None:
                return self.r.choices(xs, ws)[0]
        return self.r.choice(xs)

    # ---- literals ------------------------------------------------------------------------------------------------
    def _base_int_value(self, t):
        r = self.r
        lo, hi = tmin(t), tmax(t)
        k = r.random()
        if k < 0.30:
            return r.choice([lo, hi, lo + 1, hi - 1, 0, 1, 2, -1 if signed(t) else 3, hi // 2, hi // 2 + 1, lo // 2])
        if k < 0.45:
            b = r.randrange(1, BITS[t])
            v = (1 << b) + r.choice([-1, 0, 1])
            return max(lo, min(hi, v))
        if k < 0.60:
            return max(lo, min(hi, r.randrange(-300, 300)))
        if k < 0.70:
            return max(lo, min(hi, int(r.choice([0x55, 0xAA, 0xFF, 0xF0F0, 0x7F7F7F7F, 0x0123456789ABCDEF, 0xFEDCBA9876543210]))))
        return r.randint(lo, hi)

    def int_value(self, t):
        pol = self.policy
        if pol is not None and pol.constbuf:
            return pol.draw_int_value(t, BITS[t], signed(t), tmin(t), tmax(t), self._base_int_value)
        return self._base_int_value(t)

    def int_lit(self, t):
        return lit(t, self.int_value(t))

    def float_lit(self, t):
        if t == 'Float':
            pool = FLOAT_LITS + FLOAT_BIG if self.chance(0.4) else FLOAT_LITS
        else:
            pool = FLOAT_LITS[:18] + F32_BIG if self.chance(0.4) else FLOAT_LITS[:18]
        s = self.pick(pool)
        return f"({s})" if s.startswith('-') else s

    def str_lit(self):
        return '"' + self.pick(WORDS) + '"'

    # ---- leaves --------------------------------------------------------------------------------------------------
    def leaf(self, t, recv=False):
        pol = self.policy
        vs = self.vars_of(t)
        if pol is not None:
            want_c = pol.want_const_leaf()
            if want_c is True:
                if recv:
                    n = self.fresh('k')
                    self.w(f"let {n}: {t} = {self.lit_of(t)}")
                    self.declare(n, t)
                    pol.record_subexpr(t, n)
                    return n
                return self.lit_of(t)
            reused = pol.reuse_subexpr(t, vs)
            if reused is not None:
                return self.ident(reused, t)
            if want_c is False and vs:
                return self.ident(self.pick(vs), t)
        if vs and (recv or self.chance(0.7)):
            return self.ident(self.pick(vs), t)
        if recv:
            # a method receiver needs a typed expression: make a variable
            n = self.fresh('k')
            self.w(f"let {n}: {t} = {self.lit_of(t)}")
            self.declare(n, t)
            if pol is not None:
                pol.record_subexpr(t, n)
            return n
        return self.lit_of(t)

    def ident(self, x, t):
        """With EMI on, the variable x written as an equivalent expression (decided by the EMI random stream only)."""
        if not self.emi or self.emi_r.random() > 0.2:
            return x
        if t in INTS:
            return self.emi_r.choice([f"({x} | 0)", f"({x} ^ 0)", f"{x}.wrap_add(0)", f"{x}.wrap_sub(0)"])
        if t in FLOATS:
            return self.emi_r.choice([f"({x} * 1.0)", f"({x} - 0.0)"])
        if t == 'Bool':
            return f"({x} and true)"
        if t == 'Str':
            return f'({x} + "")'
        return x

    def lit_of(self, t):
        if t in INTS:
            return self.int_lit(t)
        if t in FLOATS:
            return self.float_lit(t)
        if t == 'Bool':
            return self.pick(['true', 'false'])
        if t == 'Str':
            return self.str_lit()
        if t == 'Char':
            return self.pick(["'a'", "'Z'", "'é'", "'日'", "'0'", "' '", "'\\n'", "'z'"])
        raise ValueError(t)

    # ---- integer expressions -------------------------------------------------------------------------------------
    def _iexp_identity(self, t, pol):
        """Generate an algebraic-identity or self-operand integer expression (safe, no overflow/div0)."""
        x = self.leaf(t, True)
        kind = pol.r.choice(['sub_self', 'xor_self', 'and_self', 'or_self', 'add_0', 'sub_0', 'or_0', 'xor_0', 'and_0',
                             'shl_0', 'shr_0', 'mul_1', 'mul_0', 'div_1', 'rem_1', 'cmp_self_t', 'cmp_self_f'])
        if kind == 'sub_self':
            return f"({x} - {x})"
        if kind == 'xor_self':
            return f"({x} ^ {x})"
        if kind == 'and_self':
            return f"({x} & {x})"
        if kind == 'or_self':
            return f"({x} | {x})"
        if kind == 'add_0':
            return f"({x} + 0)" if pol.r.random() < 0.5 else f"(0 + {x})"
        if kind == 'sub_0':
            return f"({x} - 0)"
        if kind == 'or_0':
            return f"({x} | 0)" if pol.r.random() < 0.5 else f"(0 | {x})"
        if kind == 'xor_0':
            return f"({x} ^ 0)" if pol.r.random() < 0.5 else f"(0 ^ {x})"
        if kind == 'and_0':
            return f"({x} & 0)" if pol.r.random() < 0.5 else f"(0 & {x})"
        if kind == 'shl_0':
            return f"({x} << 0)"
        if kind == 'shr_0':
            return f"({x} >> 0)"
        if kind == 'mul_1':
            return f"({x} * 1)" if pol.r.random() < 0.5 else f"(1 * {x})"
        if kind == 'mul_0':
            return f"({x} * 0)" if pol.r.random() < 0.5 else f"(0 * {x})"
        if kind == 'div_1':
            return f"({x} / 1)"
        if kind == 'rem_1':
            return f"({x} % 1)"
        if kind == 'cmp_self_t':
            op = pol.r.choice(['==', '<=', '>='])
            return f"(if {x} {op} {x} {{ {x} }} else {{ 0 }})"
        op = pol.r.choice(['!=', '<', '>'])
        return f"(if {x} {op} {x} {{ 0 }} else {{ {x} }})"

    def iexp(self, t, d=2, recv=False):
        pol = self.policy
        if pol is None:
            return self._iexp_body(t, d, recv)
        is_root = not pol._in_root
        if is_root:
            d = pol.depth_for(d)
        saved = pol.enter_iexp()
        try:
            return self._iexp_body(t, d, recv)
        finally:
            pol.leave_iexp(saved)

    def _iexp_body(self, t, d=2, recv=False):
        r = self.r
        pol = self.policy
        stop_p = pol.p_early_stop if (pol is not None and pol.resample) else 0.15
        if d <= 0 or self.chance(stop_p):
            return self.leaf(t, recv)
        if pol is not None and (pol.active_ctx == 'identities' or (pol.subexpr and pol.r.random() < pol.p_self_op)):
            if pol.r.random() < (0.45 if pol.active_ctx == 'identities' else 0.5):
                return self._iexp_identity(t, pol)
        w = BITS[t]
        default_ops = ['wadd', 'wsub', 'wmul', 'and', 'or', 'xor', 'not', 'shl', 'shr', 'rot', 'swap', 'rev', 'pc', 'div', 'mod',
                       'divlit', 'modlit', 'cond', 'conv', 'conv', 'flt', 'len', 'bits', 'neg', 'cmpint', 'rec', 'sat', 'rawadd', 'rawsub', 'rawmul', 'rawadd', 'rawsub', 'rawmul', 'rawpow']
        k = pol.pick_iexp_op(default_ops, self.pick) if pol is not None else self.pick(default_ops)
        a = lambda: self.iexp(t, d - 1, True)
        b = lambda: self.iexp(t, d - 1)
        if k == 'wadd':
            return f"{a()}.wrap_add({b()})"
        if k == 'wsub':
            return f"{a()}.wrap_sub({b()})"
        if k == 'wmul':
            return f"{a()}.wrap_mul({b()})"
        if k in ('and', 'or', 'xor'):
            op = {'and': '&', 'or': '|', 'xor': '^'}[k]
            return f"({a()} {op} {b()})"
        if k == 'not':
            return f"(~{a()})"
        if k in ('shl', 'shr'):
            op = '<<' if k == 'shl' else '>>'
            if self.chance(0.5):
                amt = str(self.pick([x for x in EDGE_SHIFT if x < w] + [r.randrange(0, w)]))
            else:
                amt = f"({self.iexp('Int', 1)} & {w - 1})"
            return f"({a()} {op} {amt})"
        if k == 'rot':
            n = self.pick(['0', '1', '-1', str(w), str(w + 1), str(-w), '3', '-3', str(w - 1), '65', f"{self.iexp('Int', 1)}"])
            return f"{a()}.rotate_{self.pick(['left', 'right'])}({n})"
        if k == 'swap':
            return f"{a()}.byte_swap()"
        if k == 'rev':
            return f"{a()}.reverse_bits()"
        if k == 'pc':
            m = self.pick(['popcount', 'leading_zeros', 'trailing_zeros'])
            return f"{a()}.{m}().to[{t}]()"
        if k in ('div', 'mod'):
            op = '/' if k == 'div' else '%'
            den = self.leaf(t, True)
            guard = f"{den} != 0 and {den} != -1" if signed(t) else f"{den} != 0"
            return f"(if {guard} {{ {a()} {op} {den} }} else {{ {b()} }})"
        if k in ('divlit', 'modlit'):
            op = '/' if k == 'divlit' else '%'
            ds = ([1] if pol is not None and pol.r.random() < 0.15 else []) + [x for x in DIVISORS if x <= tmax(t)]
            dv = self.pick(ds)
            if signed(t) and self.chance(0.4):
                dv = -dv
            return f"({a()} {op} {lit(t, dv)})"
        if k == 'cond':
            return f"(if {self.bexp(d - 1)} {{ {a()} }} else {{ {b()} }})"
        if k == 'conv':
            others = [x for x in self.types if x in INTS and x != t]
            if not others:
                return self.leaf(t, recv)
            return self.conv_int(self.pick(others), t, d)
        if k == 'flt':
            fs = [x for x in self.types if x in FLOATS]
            if not fs:
                return self.leaf(t, recv)
            ft = self.pick(fs)
            return self.conv_float_int(self.fexp(ft, d - 1, True), ft, t)
        if k == 'len':
            return f"{self.sexp(d - 1, True)}.len().to[{t}]()" if t != 'Int' else f"{self.sexp(d - 1, True)}.len()"
        if k == 'bits':
            fs = [x for x in self.types if x in FLOATS]
            if not fs:
                return self.leaf(t, recv)
            ft = self.pick(fs)
            if t in ('Int', 'I64'):
                return f"{self.fexp(ft, d - 1, True)}.bits()" if ft == 'Float' else f"{self.fexp(ft, d - 1, True)}.bits().to[{t}]()"
            return self.leaf(t, recv)
        if k == 'neg':
            if signed(t):
                x = self.leaf(t, True)
                return f"(if {x} != {lit(t, tmin(t))} {{ -{x} }} else {{ {x} }})"
            return f"{self.lit_of(t)}.wrap_sub({a()})" if False else self.leaf(t, recv)
        if k == 'cmpint':
            return f"(if {a()} < {b()} {{ {b()} }} else {{ {a()} }})"
        if k in ('rawadd', 'rawsub', 'rawmul', 'rawpow'):
            # the checked operator itself (`+ - *` trap on overflow), where a test shows that it does not overflow
            x, y = self.leaf(t, True), self.leaf(t, True)
            hi, lo = tmax(t), tmin(t)
            if k == 'rawadd':
                if signed(t):
                    g = f"(({y} >= 0 and {x} <= {lit(t, hi)} - {y}) or ({y} < 0 and {x} >= {lit(t, lo)} - {y}))"
                else:
                    g = f"{y} <= {lit(t, hi)} - {x}"
                return f"(if {g} {{ {x} + {y} }} else {{ {x} }})"
            if k == 'rawsub':
                if signed(t):
                    g = f"(({y} >= 0 and {x} >= {lit(t, lo)} + {y}) or ({y} < 0 and {x} <= {lit(t, hi)} + {y}))"
                else:
                    g = f"{x} >= {y}"
                return f"(if {g} {{ {x} - {y} }} else {{ {y} }})"
            if k == 'rawmul':
                b = int(hi ** 0.5)
                while (b + 1) * (b + 1) <= hi:
                    b += 1
                while b * b > hi:
                    b -= 1
                g = f"{x} <= {lit(t, b)} and {y} <= {lit(t, b)}" + (f" and {x} >= {lit(t, -b)} and {y} >= {lit(t, -b)}" if signed(t) else "")
                return f"(if {g} {{ {x} * {y} }} else {{ {x} }})"
            e = self.pick([2, 3, 5])
            b = int(round(hi ** (1.0 / e)))
            while b ** e > hi:
                b -= 1
            g = f"{x} <= {lit(t, b)}" + (f" and {x} >= {lit(t, -b)}" if signed(t) else "")
            return f"(if {g} {{ {x} ** {e} }} else {{ {x} }})" if t in ('Int',) else f"(if {g} {{ {x}.pow({e}) }} else {{ {x} }})" if False else self.leaf(t, recv)
        if k == 'rec':
            return self.leaf(t, recv)
        if k == 'sat':
            x = self.leaf(t, True)
            y = self.leaf(t, True)
            if t == 'Int':
                return f"(if {y} > 0 and {x} > {tmax(t)} - {y} {{ {tmax(t)} }} else {{ {x}.wrap_add({y}) }})" if self.chance(0.5) else f"{x}.max({y})"
            return f"(if {x} < {y} {{ {y} }} else {{ {x} }})"
        return self.leaf(t, recv)

    def conv_int(self, s, t, d=1):
        """An expression of type t from an integer expression of type s, guarded so that it does not trap."""
        x = self.leaf(s, True) if self.chance(0.6) else self.tmpvar(s, self.iexp(s, max(d - 1, 0), True))
        if s == t:
            return x
        conds = []
        if tmin(s) < tmin(t):
            conds.append(f"{x} >= {lit(s, tmin(t))}")
        if tmax(s) > tmax(t):
            conds.append(f"{x} <= {lit(s, tmax(t))}")
        conv = f"{x}.to[{t}]()"
        if not conds:
            return conv
        return f"(if {' and '.join(conds)} {{ {conv} }} else {{ {self.lit_of(t)} }})"

    def tmpvar(self, t, e):
        n = self.fresh('k')
        self.w(f"let {n}: {t} = {e}")
        self.declare(n, t)
        if self.policy is not None:
            self.policy.record_subexpr(t, n)
        return n

    def conv_float_int(self, x, ft, t):
        """Integer of type t from the float expression x (a typed leaf or call) of type ft; no trap."""
        if ft == 'F32':
            x = self.tmpvar('Float', f"{x}.to[Float]()")
        else:
            x = self.tmpvar('Float', x)   # always a new variable: the text of x must not decide how many variables there are (EMI wraps variables)
        lo, hi = tmin(t), tmax(t)
        if BITS[t] == 64:
            lo_s = "-9223372036854775808.0" if signed(t) else "-1.0"
            hi_s = "9223372036854775808.0" if signed(t) else "18446744073709551616.0"
            lo_op = ">=" if signed(t) else ">"
        else:
            lo_s, hi_s, lo_op = f"{lo - 1}.0", f"{hi + 1}.0", ">"
        return f"(if {x} {lo_op} {lo_s} and {x} < {hi_s} {{ {x}.to[{t}]() }} else {{ {self.lit_of(t)} }})"

    # ---- float expressions ---------------------------------------------------------------------------------------
    def fexp(self, t, d=2, recv=False):
        if d <= 0 or self.chance(0.15):
            return self.leaf(t, recv)
        k = self.pick(['add', 'sub', 'mul', 'div', 'neg', 'abs', 'sqrt', 'floor', 'ceil', 'round', 'trunc', 'min', 'max', 'powi', 'math',
                       'cond', 'fromint', 'fromint', 'conv', 'fract', 'fma', 'bits', 'mix', 'hypot', 'copysign'])
        a = lambda: self.fexp(t, d - 1, True)
        b = lambda: self.fexp(t, d - 1)
        if k in ('add', 'sub', 'mul', 'div'):
            op = {'add': '+', 'sub': '-', 'mul': '*', 'div': '/'}[k]
            return f"({a()} {op} {b()})"
        if k == 'neg':
            return f"(-{a()})"
        if k == 'abs':
            return f"{a()}.abs()"
        if k == 'sqrt':
            x = self.leaf(t, True)
            return f"(if {x} >= 0.0 {{ {x}.sqrt() }} else {{ {b()} }})"
        if k in ('floor', 'ceil', 'round', 'trunc', 'fract'):
            return f"{a()}.{k}()"
        if k in ('min', 'max'):
            return f"{a()}.{k}({b()})"
        if k == 'powi':
            return f"{a()}.powi({self.pick(['0', '1', '2', '3', '-1', '-2', '7', '10', '-3'])})"
        if k == 'math':
            fn = self.pick(['sin', 'cos', 'tan', 'atan', 'exp', 'ln', 'cbrt', 'sinh', 'cosh', 'tanh', 'asin', 'acos', 'log2', 'log10', 'exp2', 'expm1', 'log1p', 'erf'])
            if t == 'F32' and fn not in ('sin', 'cos', 'tan', 'atan', 'exp', 'ln', 'cbrt', 'asin', 'acos'):
                return self.leaf(t, recv)
            return f"{a()}.{fn}()"
        if k == 'hypot':
            return f"{a()}.atan2({b()})"
        if k == 'copysign':
            return f"{a()}.min({b()}).max({b()})"
        if k == 'cond':
            return f"(if {self.bexp(d - 1)} {{ {a()} }} else {{ {b()} }})"
        if k == 'fromint':
            its = [x for x in self.types if x in INTS]
            it = self.pick(its)
            return f"{self.iexp(it, d - 1, True)}.to[{t}]()"
        if k == 'conv':
            o = 'F32' if t == 'Float' else 'Float'
            if o in self.types:
                return f"{self.fexp(o, d - 1, True)}.to[{t}]()"
            return self.leaf(t, recv)
        if k == 'fma':
            return f"({a()} * {b()} + {b()})"
        if k == 'bits':
            if t == 'F32':
                return f"F32.from_bits({self.conv_int(self.pick([x for x in self.types if x in INTS] or ['Int']), 'U32', 1) if False else self.iexp('U32', 1)}.to[Int]())" if 'U32' in self.types else self.leaf(t, recv)
            return f"Float.from_bits({self.iexp('Int', 1)})"
        if k == 'mix':
            return f"({a()} * {self.float_lit(t)} - {b()})"
        return self.leaf(t, recv)

    # ---- bool expressions ----------------------------------------------------------------------------------------
    def bexp(self, d=2):
        r = self.r
        pol = self.policy
        if pol is not None and d > 0 and pol.r.random() < 0.18:
            bk = pol.r.choice(['self_char', 'const_char', 'const_bool', 'self_bool', 'rem_pow2'])
            if bk == 'self_char':
                c = self.tmpvar('Char', self.cexp())
                op = pol.r.choice(['==', '!=', '<', '<=', '>', '>='])
                return f"({c} {op} {c})"
            if bk == 'const_char':
                op = pol.r.choice(['==', '!=', '<', '<=', '>', '>='])
                return f"({self.lit_of('Char')} {op} {self.lit_of('Char')})"
            if bk == 'const_bool':
                op = pol.r.choice(['==', '!='])
                return f"({pol.r.choice(['true', 'false'])} {op} {pol.r.choice(['true', 'false'])})"
            if bk == 'self_bool':
                vs = self.vars_of('Bool')
                if vs:
                    bv = pol.r.choice(vs)
                    op = pol.r.choice(['==', '!='])
                    return f"({bv} {op} {bv})"
            if bk == 'rem_pow2':
                its = [x for x in self.types if x in INTS]
                it = pol.r.choice(its)
                p2 = pol.r.choice([2, 4, 8, 16, 32, 64])
                if p2 <= tmax(it):
                    x = self.leaf(it, True)
                    op = pol.r.choice(['==', '!='])
                    return f"(({x} % {p2}) {op} 0)"
        if d <= 0 or self.chance(0.2):
            vs = self.vars_of('Bool')
            if vs and self.chance(0.5):
                return self.pick(vs)
            return self.cmp()
        k = self.pick(['cmp', 'cmp', 'cmp', 'and', 'or', 'not', 'nan', 'str', 'xor'])
        if k == 'cmp':
            return self.cmp(d)
        if k == 'and':
            return f"({self.bexp(d - 1)} and {self.bexp(d - 1)})"
        if k == 'or':
            return f"({self.bexp(d - 1)} or {self.bexp(d - 1)})"
        if k == 'not':
            return f"(not {self.bexp(d - 1)})"
        if k == 'xor':
            return f"({self.bexp(d - 1)} != {self.bexp(d - 1)})"
        if k == 'nan':
            fs = [x for x in self.types if x in FLOATS]
            if fs:
                x = self.fexp(self.pick(fs), 1, True)
                return f"{x}.{self.pick(['is_nan', 'is_nan'])}()"
            return self.cmp(d)
        if k == 'str':
            s = self.sexp(d - 1, True)
            return f"{s}.{self.pick(['contains', 'starts_with', 'ends_with'])}({self.sexp(0)})"
        return self.cmp(d)

    def cmp(self, d=1):
        t = self.pick(self.types + (['Str'] if self.chance(0.15) else []))
        op = self.pick(['==', '!=', '<', '<=', '>', '>='])
        if t in INTS:
            return f"({self.iexp(t, d, True)} {op} {self.iexp(t, d)})"
        if t in FLOATS:
            return f"({self.fexp(t, d, True)} {op} {self.fexp(t, d)})"
        return f"({self.sexp(d, True)} {op} {self.sexp(d)})"

    # ---- string expressions --------------------------------------------------------------------------------------
    def sexp(self, d=2, recv=False):
        if d <= 0 or self.chance(0.2):
            return self.leaf('Str', recv)
        k = self.pick(['cat', 'interp', 'upper', 'lower', 'trim', 'rev', 'repeat', 'replace', 'slice', 'pad', 'radix', 'fixed', 'show',
                       'join', 'chars', 'strip', 'cond', 'char', 'fromcode', 'zfill', 'split'])
        a = lambda: self.sexp(d - 1, True)
        if k == 'cat':
            return f"({a()} + {self.sexp(d - 1)})"
        if k == 'interp':
            parts = []
            for _ in range(self.r.randrange(1, 4)):
                parts.append(self.pick(['x', 'x', 'lit']))
            out = ""
            for p in parts:
                if p == 'lit':
                    out += self.pick(["a", ", ", "é", " = ", "{{"]).replace("{{", "\\{")
                else:
                    ts = self.types + ['Bool', 'Str']
                    t = self.pick(ts)
                    out += "{" + self.expr_of(t, d - 1) + "}"
            return '"' + out + '"'
        if k in ('upper', 'lower', 'trim', 'rev'):
            return f"{a()}.{k}()"
        if k == 'repeat':
            return f"{a()}.repeat({self.pick(['0', '1', '2', '3'])})"
        if k == 'replace':
            return f"{a()}.replace({self.pick(['\"a\"', '\"é\"', '\" \"', '\"ab\"', '\"\"' if False else '\"l\"'])}, {self.pick(['\"-\"', '\"日日\"', '\"\"', '\"x\"'])})"
        if k == 'slice':
            s = self.leaf('Str', True)
            i = self.tmpvar('Int', f"({self.iexp('Int', 1)} & 7)")
            j = self.tmpvar('Int', f"{i} + ({self.iexp('Int', 1)} & 7)")
            n = self.tmpvar('Int', f"{s}.len()")
            return f"(if {j} <= {n} {{ {s}[{i}..{j}] }} else {{ {s} }})"
        if k == 'pad':
            return f"{a()}.{self.pick(['pad_left', 'pad_right'])}({self.pick(['0', '3', '8', '12'])})"
        if k == 'radix':
            it = self.pick([x for x in self.types if x in INTS])
            m = self.pick(['hex', 'bin', 'radix'])
            if m == 'radix':
                return f"{self.iexp(it, d - 1, True)}.radix({self.pick(['2', '3', '7', '8', '10', '16', '36'])})"
            return f"{self.iexp(it, d - 1, True)}.{m}()"
        if k == 'fixed':
            fs = [x for x in self.types if x in FLOATS]
            if not fs:
                return self.leaf('Str', recv)
            return f"{self.fexp(self.pick(fs), d - 1, True)}.fixed({self.pick(['0', '1', '2', '5', '10'])})"
        if k == 'show':
            t = self.pick(self.types)
            return f"{self.expr_of(t, d - 1, True)}.show()"
        if k == 'join':
            return f"{a()}.split({self.pick(['\" \"', '\",\"', '\"a\"', '\"\"'])}).join({self.pick(['\"|\"', '\"\"', '\", \"'])})"
        if k == 'chars':
            return f"{a()}.chars().reversed().map(|c| c.upper()).map(|c| \"{{c}}\").join(\"\")"
        if k == 'strip':
            return f"{a()}.{self.pick(['strip_prefix', 'strip_suffix'])}({self.pick(['\"a\"', '\"é\"', '\" \"'])}).unwrap_or({self.sexp(0)})"
        if k == 'cond':
            return f"(if {self.bexp(d - 1)} {{ {a()} }} else {{ {self.sexp(d - 1)} }})"
        if k == 'char':
            return f"\"{{{self.cexp()}}}\""
        if k == 'fromcode':
            return f"\"{{Char.from_code(65 + ({self.iexp('Int', 1)} & 63))}}\""
        if k == 'zfill':
            return f"{a()}.zfill({self.pick(['3', '6'])})"
        if k == 'split':
            return f"{a()}.split({self.pick(['\"a\"', '\" \"', '\"\"', '\",\"'])}).show()"
        return self.leaf('Str', recv)

    def cexp(self):
        if self.chance(0.5):
            return self.lit_of('Char')
        return f"Char.from_code(97 + ({self.iexp('Int', 1)} & 15))"

    def expr_of(self, t, d=1, recv=False):
        if t in INTS:
            return self.iexp(t, d, recv)
        if t in FLOATS:
            return self.fexp(t, d, recv)
        if t == 'Bool':
            return self.bexp(d)
        if t == 'Str':
            return self.sexp(d, recv)
        raise ValueError(t)


def gen_program(seed, kinds=None):
    from blocks import build_program
    return build_program(seed)


def main(argv):
    out = None
    args = []
    i = 1
    while i < len(argv):
        if argv[i] == '-o':
            out = argv[i + 1]
            i += 2
        else:
            args.append(argv[i])
            i += 1
    seed = int(args[0]) if args else 1
    count = int(args[1]) if len(args) > 1 else 1
    from blocks import build_file
    text = build_file(seed, count)
    if out:
        with open(out, 'w', encoding='utf-8', newline='\n') as f:
            f.write(text)
    else:
        sys.stdout.buffer.write(text.encode('utf-8'))


if __name__ == '__main__':
    main(sys.argv)
