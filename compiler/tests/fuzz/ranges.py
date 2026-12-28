"""Programs aimed at the integer ranges of the native code (`ranges.sq`), sums under a condition (`opt_sum.sq`), equal calls made once
(`opt.sq`) and the short forms of a division: values at the ends of their types, indexes near a length, arms that give one sum to several
variables.

    python ranges.py --siq PATH --work DIR [--seeds FIRST COUNT] [--batch N] [--kinds general,indexes,sums] [--flat]
    python ranges.py --print KIND SEED [COUNT]

Each function runs on ten rows of arguments. The interpreter without the optimizer is the oracle; native code with and without the optimizer (and
with `--flat-lists` for `--flat`) must print the same, a trap must have the same message and line. Where a build with `--contain-traps`
exists (x86-64 Windows and Linux) one run has all rows; elsewhere the program is started again after the row that trapped.
Standard library only.
"""
import argparse
import os
import platform
import random
import re
import shutil
import subprocess
import sys

TOP = (1 << 63) - 1


BOT = -(1 << 63)


R = {'Int': (BOT, TOP), 'I8': (-128, 127), 'U8': (0, 255), 'I32': (-(1 << 31), (1 << 31) - 1), 'I16': (-32768, 32767), 'U32': (0, (1 << 32) - 1), 'U64': (0, (1 << 64) - 1)}


def lit(v):
    if v == BOT:
        return '(0-9223372036854775807-1)'
    return str(v) if v >= 0 else f'({v})'


SMALL = [0, 1, 2, 3, 4, 5, 7, 8, 10, 16, 63, 64, 100]


DIV = [2, 3, 5, 7, 8, 10, 16, 64, 100, 1000, 4096, 8192, 1 << 31, 1 << 62, -1, -2, -3, -7, -8, -16]


BIG = [TOP, TOP - 1, TOP - 5, TOP - 64, BOT, BOT + 1, BOT + 5, 1 << 62, -(1 << 62), 1 << 31, 1 << 32, 3037000499, 3037000500, -3037000500, (1 << 62) - 1]


CMP = ['<', '<=', '>', '>=', '==', '!=']


class General:

    def __init__(s, seed):
        s.r = random.Random(seed)
        s.seed = seed
        s.out = []
        s.ind = 0
        s.n = 0
        s.scopes = [{}]
        s.loop = 0
        s.lists = ['xs', 'ys']
        s.budget = 26

    def w(s, t):
        s.out.append(' ' * s.ind + t)

    def new(s, p='v'):
        s.n += 1
        return f'{p}{s.n}'

    def vars(s, t, mut=False):
        return [k for d in s.scopes for k, (u, m) in d.items() if u == t and (m or not mut)]

    def decl(s, n, t, m):
        s.scopes[-1][n] = (t, m)

    def const(s, t):
        r = s.r
        lo, hi = R[t]
        if r.random() < 0.8:
            return str(r.choice([0, 1, 1, 2, 3, 5, 7, 8, 10, 16]))
        if t == 'Int':
            v = r.choice(SMALL * 3 + [-x for x in SMALL] + BIG)
        else:
            v = r.choice([0, 1, 2, 3, 5, 7, 8, lo, lo + 1, hi, hi - 1, hi // 2, hi // 2 + 1] + ([-1, -2, -3, -8] if lo < 0 else []))
        if t == 'U64':
            v = r.choice([0, 1, 2, 3, 7, 8, 10, 64, 1 << 62, TOP, TOP - 1])
        if t in ('Int',):
            return lit(v)
        return f'({v}).to[{t}]()' if t == 'X' else f'{v}' if v >= 0 else f'({v})'

    def atom(s, t):
        r = s.r
        vs = s.vars(t)
        k = r.random()
        if t == 'Int' and k < 0.12:
            return f'{r.choice(s.lists)}.len()'
        if vs and k < 0.8:
            return r.choice(vs)
        if not vs:
            return s.const(t) if t != 'Int' else s.const(t)
        return s.const(t)

    def expr(s, t, d=2):
        r = s.r
        if d <= 0 or r.random() < 0.15:
            return s.atom(t)
        k = r.random()
        if t == 'Int' and k < 0.07:
            i = s.index()
            return i
        if t == 'Int' and k < 0.14:
            u = r.choice(['I8', 'U8', 'I32', 'U32', 'I16'])
            vs = s.vars(u)
            if vs:
                return f'{r.choice(vs)}.to[Int]()'
        if k < 0.22:
            return f"({s.expr(t, d - 1)}{r.choice('+-')}{s.expr(t, d - 1)})"
        if k < 0.38:
            return f"({s.small(t)}{r.choice('++-*')}{s.small(t)})" if t[0] != 'U' else f"({s.small(t)}{r.choice('++*')}{s.small(t)})"
        if k < 0.41:
            return f'({s.expr(t, d - 1)}*{s.atom(t)})'
        if k < 0.68:
            dv = lit(r.choice(DIV)) if t == 'Int' else str(r.choice([2, 3, 7, 8, 16, 100]))
            if r.random() < 0.3:
                dv = s.atom(t)
            return f"({s.expr(t, d - 1)}{r.choice(['/', '%', '%'])}{dv})"
        if k < 0.8:
            m = str(r.choice([1, 3, 7, 15, 63, 100, 127])) if r.random() < 0.7 else s.atom(t)
            return f"({s.expr(t, d - 1)}{r.choice(['&', '&', '|', '^'])}{m})"
        if k < 0.88:
            b = {'Int': 64, 'U64': 64, 'I8': 8, 'U8': 8, 'I16': 16, 'I32': 32, 'U32': 32}[t]
            sh = str(r.choice([0, 1, 2, 3, b // 2, b - 1])) if r.random() < 0.8 else f"({s.atom('Int')}&{(b - 1 if r.random() < 0.85 else 2 * b - 1)})" if t == 'Int' else str(b - 2)
            return f"({s.expr(t, d - 1)}{r.choice(['<<', '>>', '>>'])}{sh})"
        if k < 0.91 and t == 'Int':
            a, b = (s.atom(t), s.atom(t))
            return r.choice([f'min({a},{b})', f'max({a},{b})', f'(-{a})', f'abs({a})', f'(~{a})'])
        if k < 0.98 and t == 'Int':
            a, b = s.pargs()
            f = r.choice(['pa', 'pb', 'pc'])
            return f"({f}({a},{b})+{f}({a},{(b if r.random() < 0.8 else s.atom('Int'))}))"
        return s.atom(t)

    def small(s, t):
        k = s.r.choice([2, 3, 4, 8, 10])
        a = s.atom(t)
        return s.r.choice([f'({a}%{k})', f'({a}&{k - 1})', f'({a}/{k}%5)', str(k)]) if t != 'Int' or s.r.random() < 0.7 else f'({a}%{s.r.choice([100, 4096, 1 << 31, 3037000500])})'

    def pargs(s):
        return (s.atom('Int'), str(s.r.choice([0, 1, 2, 3, 64])))

    def index(s):
        r = s.r
        x = r.choice(s.lists)
        a = s.atom('Int')
        k = r.random()
        if k < 0.12:
            return f'{x}[{a}%{x}.len()]'
        if k < 0.4:
            return f'{x}[abs({a}%{x}.len())]'
        if k < 0.46:
            return f"{x}[{x}.len()-{r.choice(['1', '2', '3', a, f'({a}&3)'])}]"
        if k < 0.48:
            return f'{x}[({x}.len()-1)/2]'
        return f"{x}[{a}{r.choice(['', '&3', '&3'])}]" if r.random() < 0.35 else f'(if {x}.len()>0{{{x}[abs({a}%{x}.len())]}}else{{{a}}})'

    def cond(s, d=1):
        r = s.r
        t = r.choice(['Int'] * 6 + ['I8', 'U8', 'I32', 'U64'])
        a = s.atom(t) if r.random() < 0.75 else s.expr(t, 1)
        b = s.atom(t)
        if t == 'Int' and r.random() < 0.35:
            b = f'{r.choice(s.lists)}.len()'
        c = f'{a}{r.choice(CMP)}{b}'
        if d and r.random() < 0.3:
            c = f"{c} {r.choice(['and', 'and', 'or'])} {s.cond(0)}"
        elif r.random() < 0.08:
            c = f'not({c})'
        return c

    def guard(s):
        """a condition which bounds an integer, and a body using it near the bound"""
        r = s.r
        t = r.choice(['Int'] * 4 + ['I8', 'U8', 'I32', 'U64'])
        vs = s.vars(t)
        if not vs:
            return
        v = r.choice(vs)
        lo, hi = R[t]
        k = r.choice([1, 1, 2, 3, 5, 100 if hi > 127 else 9])
        L = lit if t == 'Int' else str
        e = r.choice([-1, 0, 0, 1])
        form = r.randrange(9 if t == 'Int' else 6)
        z = s.new('g')

        def lim(x):
            return L(max(lo, min(min(hi, TOP), x)))
        H = min(hi, TOP)
        if form == 0:
            c, b = (f'{v}<{lim(H - k + 1 + e)}', f'{v}+{k}')
        elif form == 1:
            c, b = (f'{v}<={lim(H - k + e)}', f'{v}+{k}')
        elif form == 2:
            c, b = (f'{v}>{lim(lo + k - 1 + e)}', f'{v}-{k}')
        elif form == 3:
            c, b = (f'{v}>={lim(lo + k + e)}', f'{v}-{k}')
        elif form == 4:
            y = s.atom(t)
            c, b = (f"{y}{r.choice(['>', '>=', '!='])}{r.choice(['0', '1'])}", f"{v}{r.choice('/%')}{y}")
            if y.lstrip('(-').split(')')[0].isdigit():
                return
        elif form == 5:
            y = s.atom(t)
            c, b = (f"{v}{r.choice(['<', '<='])}{y}", f'{v}+{r.choice([1, 1, 2])}')
        elif form == 6:
            c, b = (f'{v}>=0 and {v}<{lit((1 << 62) + r.choice([-1, 0, 1]))}', r.choice([f'{v}*2', f'{v}+{v}', f'{v}+{v}+1', f'{v}*2+1']))
        elif form == 7:
            c, b = (f'{v}>{lit(-3037000500 + r.choice([-1, 0, 1]))} and {v}<{lit(3037000500 + r.choice([-1, 0, 1]))}', f'{v}*{v}')
        else:
            x = r.choice(s.lists)
            c = r.choice([f'{v}>=0 and {v}<{x}.len()', f'{v}>=0 and {v}<={x}.len()', f'{v}<{x}.len()', f'{v}<{x}.len() and {v}> -2', f'{v}+1<{x}.len() and {v}>=0', f'{v}>0 and {v}<={x}.len()'])
            b = r.choice([f'{x}[{v}]', f'{x}[{v}]', f'{x}[{v}+1]', f'{x}[{v}-1]', f'{x}[{x}.len()-{v}]', f'{x}[{x}.len()-1-{v}]'])
            if r.random() < 0.15:
                b = b.replace('xs', 'ys')
        if r.random() < 0.25 and ' and ' not in c:
            neg = {'<': '>=', '<=': '>', '>': '<=', '>=': '<', '!=': '=='}
            for o in ['>=', '<=', '!=', '<', '>']:
                if o in c:
                    c = c.replace(o, neg[o], 1)
                    break
            s.w(f'if {c}{{')
            s.w(' h=h.wrap_add(1)')
            s.w('}else{')
        else:
            s.w(f'if {c}{{')
        s.ind += 1
        s.w(f'let {z}={b}')
        s.mixv(z, t if form < 8 else 'Int')
        s.scopes.append({})
        s.decl(z, t, False)
        if r.random() < 0.3 and s.budget > 0:
            s.stmt()
        s.scopes.pop()
        s.ind -= 1
        s.w('}')

    def mixv(s, e, t):
        if t == 'Int':
            s.w(f'h=mix(h,{e})')
        elif t == 'U64':
            s.w(f'h=mix(h,({e}>>1).to[Int]())')
        else:
            s.w(f'h=mix(h,{e}.to[Int]())')

    def sums(s):
        r = s.r
        t = r.choice(['Int'] * 4 + ['I8', 'U8', 'U64'])
        ms = s.vars(t, True)
        if len(ms) < 2:
            return
        s.w(f'if {s.cond(0)}{{')
        s.ind += 1
        for _ in range(r.choice([1, 1, 2, 3])):
            k = r.randrange(5)
            a, b = (r.choice(ms), r.choice(ms))
            c = s.atom(t)
            if k == 0:
                q = s.new('t')
                s.w(f"let {q}={a}{r.choice('++-')}{b}")
                s.w(f'{a}={q}')
                s.w(f'{b}={q}')
            elif k == 1:
                s.w(f"{a}{r.choice('+-')}={c}")
            elif k == 2:
                s.w(f'{a}={c}+{b}')
            elif k == 3:
                s.w(f"{a}={b}{r.choice('+-')}{c}")
            else:
                s.w(f'{a}={b}')
        s.ind -= 1
        if r.random() < 0.2:
            s.w('}else{')
            s.w(f" {r.choice(ms)}{r.choice('+-')}={s.atom(t)}")
        s.w('}')

    def block(s, n):
        s.scopes.append({})
        s.ind += 1
        c = len(s.out)
        for _ in range(n):
            s.stmt()
        if len(s.out) == c:
            s.w('h=h.wrap_add(3)')
        s.ind -= 1
        s.scopes.pop()

    def stmt(s):
        r = s.r
        s.budget -= 1
        if s.budget < 0:
            return
        k = r.random()
        if k < 0.16:
            return s.guard()
        if k < 0.3:
            return s.sums()
        if k < 0.42:
            t = r.choice(['Int'] * 5 + ['I8', 'U8', 'I32', 'U64'])
            v = s.new()
            m = r.random() < 0.6
            e = s.expr(t)
            s.w(f"{('var' if m else 'let')} {v}:{t}={e}")
            s.decl(v, t, m)
            s.mixv(v, t)
            return
        if k < 0.54:
            t = r.choice(['Int'] * 5 + ['I8', 'U8', 'I32', 'U64'])
            vs = s.vars(t, True)
            if vs:
                s.w(f'{r.choice(vs)}={s.expr(t)}')
            return
        if k < 0.6:
            vs = s.vars('Int', True)
            if len(vs) > 1:
                a, b = r.sample(vs, 2)
                s.w(f"({a},{b})=({s.atom('Int')},{r.choice([a, a + '+1', s.atom('Int')])})")
            return
        if k < 0.72:
            s.w(f'if {s.cond()}{{')
            s.block(r.randint(1, 3))
            if r.random() < 0.5:
                s.w('}else{')
                s.block(r.randint(1, 2))
            s.w('}')
            return
        if k < 0.76:
            v = s.vars('Int')
            x = s.new('sel')
            a, b, c, d = [s.atom('Int') for _ in range(4)]
            s.w(f'let {x}=match {r.choice(v)}&3{{0=>{a}')
            s.w(f'1=>{b}')
            s.w(f'2=>{c}')
            s.w(f'_=>{d}}}')
            s.decl(x, 'Int', False)
            s.mixv(x, 'Int')
            return
        if k < 0.92 and s.loop < 2:
            i = s.new('i')
            s.loop += 1
            q = r.random()
            if q < 0.35:
                hi = r.choice(['xs.len()', 'ys.len()', 'xs.len()-1', 'xs.len()+1', f"({s.atom('Int')}&7)", '5', 'xs.len()/2'])
                lo = r.choice(['0', '0', '0', '1', '2', '(-1)'])
                s.w(f'for {i} in {lo}..{hi}{{')
                s.scopes.append({})
                s.decl(i, 'Int', False)
                s.block(r.randint(1, 4))
                s.scopes.pop()
                s.w('}')
            elif q < 0.5:
                s.w(f'for {i} in {r.choice(s.lists)}{{')
                s.scopes.append({})
                s.decl(i, 'Int', False)
                s.block(r.randint(1, 3))
                s.scopes.pop()
                s.w('}')
            else:
                f = s.new('f')
                st = r.choice(['1', '1', '2', '3', s.atom('Int')])
                dn = r.random() < 0.4
                init = r.choice(['0', '1', s.atom('Int'), 'xs.len()', 'xs.len()-1', lit(TOP - 3), lit(BOT + 3)])
                lim = r.choice(['xs.len()', 'ys.len()', s.atom('Int'), lit(TOP), lit(TOP - 1), '9']) if not dn else r.choice(['0', '1', '(-1)', s.atom('Int'), lit(BOT), lit(BOT + 1)])
                s.w(f'var {i}={init}')
                s.w(f'var {f}=0')
                s.decl(i, 'Int', r.random() < 0.3)
                s.decl(f, 'Int', False)
                s.w(f"while {i}{(r.choice(['>', '>=', '!=']) if dn else r.choice(['<', '<=', '!=']))}{lim} and {f}<9{{")
                s.block(r.randint(1, 3))
                s.ind += 1
                if r.random() < 0.25:
                    s.w(f'if {s.cond(0)}{{')
                    s.w(f" {r.choice(['break', 'break', i + '=' + s.atom('Int')])}")
                    s.w('}')
                if r.random() < 0.35:
                    s.w(f'h=mix(h,{r.choice(s.lists)}[{i}])')
                s.w(f"{i}{('-' if dn else '+')}={st}")
                s.w(f'{f}+=1')
                s.ind -= 1
                s.w('}')
                s.mixv(i, 'Int')
            s.loop -= 1
            return
        if k < 0.97:
            x = r.choice(s.lists)
            s.w(r.choice([f"{x}.push({s.atom('Int')})", f"let _{s.new('p')}={x}.pop()", f"{x}[{s.atom('Int')}&3]={s.atom('Int')}", f"if {x}.len()>0{{\n{x}[{x}.len()-1]={s.atom('Int')}\n}}", f'shrink(mut {x})', f"{x}=[{s.atom('Int')},2]", f"bump(mut {r.choice(s.vars('Int', True) or ['h'])})"]))
            return
        s.w(f'if {s.cond(0)}{{')
        s.w(f' return h')
        s.w('}')

    def fn(s, name):
        s.w(f'fn {name}(a:Int,b:Int,c:Int,xs0:List[Int],ys0:List[Int])->Int{{')
        s.ind = 1
        for l in ['var h=7', 'var xs=xs0', 'var ys=ys0', 'var p=a', 'var q=b', 'var z=c']:
            s.w(l)
        s.w('var n8:I8=((a&255)-128).to[I8]()')
        s.w('var u8:U8=(b&255).to[U8]()')
        s.w('var n32:I32=((c&4294967295)-2147483648).to[I32]()')
        s.w('var u64:U64=(b&9223372036854775807).to[U64]()+(a&9223372036854775807).to[U64]()')
        s.w('var m8:I8=((b&255)-128).to[I8]()')
        s.w('var w64:U64=(c&9223372036854775807).to[U64]()')
        s.scopes = [{'a': ('Int', False), 'b': ('Int', False), 'c': ('Int', False), 'p': ('Int', True), 'q': ('Int', True), 'z': ('Int', True), 'n8': ('I8', True), 'm8': ('I8', True), 'u8': ('U8', True), 'n32': ('I32', True), 'u64': ('U64', True), 'w64': ('U64', True)}]
        for _ in range(s.r.randint(4, 8)):
            s.stmt()
        for v, t in [('p', 'Int'), ('q', 'Int'), ('z', 'Int'), ('n8', 'I8'), ('m8', 'I8'), ('u8', 'U8'), ('n32', 'I32'), ('u64', 'U64'), ('w64', 'U64'), ('xs.len()', 'Int'), ('ys.len()', 'Int')]:
            s.mixv(v, t)
        s.w('for e in xs{')
        s.w(' h=mix(h,e)')
        s.w('}')
        s.w('h')
        s.ind = 0
        s.w('}')
        return '\n'.join(s.out)


PRE = 'use std.task\nfn mix(h:Int,x:Int)->Int{\n(h^x).wrap_mul(1099511628211)^(h>>29)\n}\nfn shrink(mut l:List[Int]){\nlet _x=l.pop()\n}\nfn bump(mut v:Int){\nv+=1\n}\nfn pa(x:Int,k:Int)->Int{\nvar t=x\nfor i in 0..6{\nt=(t^i).wrap_mul(31)%1000003\nif t%7==3{\nt+=k\n}\n}\nt\n}\nfn pb(x:Int,k:Int)->Int{\nvar t=0\nfor i in 0..5{\nt+=(x%1000)/k+i\n}\nt\n}\nfn pc(x:Int,k:Int)->Int{\nlet l=[k,x,3,4]\nvar t=0\nfor i in 0..l.len(){\nif l[i]>k{\nt+=l[i]\n}\n}\nt%(k+1)\n}\n'


def inputs(seed, n):
    r = random.Random(seed * 7919 + 1)
    o = []
    for j in range(n):
        pick = lambda: r.choice(SMALL + [-1, -2, -3, -8, -100]) if r.random() < 0.72 else r.choice(BIG) if r.random() < 0.6 else r.randrange(BOT, TOP)
        ln = r.choice([0, 1, 2, 3, 4, 4, 6, 9])
        l = [pick() if r.random() < 0.25 else r.randint(-9, 9) for _ in range(ln)]
        m = [r.randint(-5, 12) for _ in range(r.choice([0, 1, 3, 5, 8]))]
        o.append((pick(), pick(), pick(), l, m))
    return o


class Indexes(General):

    def ix(s):
        """an index expression related to a length"""
        r = s.r
        x = r.choice(['xs', 'xs', 'ys'])
        vs = s.vars('Int')
        v = r.choice(vs)
        L = r.choice([f'{x}.len()', s.lens.get(x) or f'{x}.len()'])
        k = r.choice(['1', '1', '2', '3', '0', r.choice(vs), f'({r.choice(vs)}&3)'])
        return (x, r.choice([v, v, f'{v}%{L}', f'{v}%{L}', f'({v}&15)%{L}', f'{L}-{k}', f'{L}-1-{v}', f'{v}-{k}', f'{v}+{k}', f'({L}-{k})/2', f'({v}&7)-{k}', f'{L}%4', f'{L}-({v}&3)-1', f'{L}%({v}&3)', f'{L}/2', f'({v}+{L})/2']))

    def chain(s):
        r = s.r
        x, e = s.ix()
        i = s.new('j')
        s.w(f'let {i}={e}')
        s.decl(i, 'Int', False)
        vs = s.vars('Int')
        L = r.choice([f'{x}.len()', s.lens.get(x) or f'{x}.len()', f'{r.choice(vs)}'])
        c = []
        if r.random() < 0.75:
            c.append(r.choice([f'{i}>=0', f'{i}>=0', f'{i}> -1', f'0<={i}', f'{i}>0', f'{i}>= -1', f'{i}!= -1']))
        if r.random() < 0.7:
            c.append(r.choice([f'{i}<{L}', f'{i}<{L}', f'{L}>{i}', f'{i}<={L}', f'{i}!={L}', f'{i}<{L}-1', f'{i}+1<{L}', f'{i}<{r.choice(vs)}', f'{i}<={L}-1', f'{i}=={L}']))
        if r.random() < 0.35:
            c.append(r.choice([f'{L}<={x}.len()', f'{L}<{x}.len()', f'{L}=={x}.len()', f'{r.choice(vs)}<{x}.len()', f"{x}.len()>{r.choice(['0', '1', '2', i])}"]))
        r.shuffle(c)
        if c:
            if r.random() < 0.25 and len(c) == 1:
                s.w(f'if not({c[0]}){{')
                s.w(' h=mix(h,1)')
                s.w('}else{')
            else:
                s.w('if ' + ' and '.join(c) + '{')
            s.ind += 1
        s.scopes.append({})
        for _ in range(r.randint(1, 3)):
            q = r.random()
            y = x if r.random() < 0.93 else 'ys'
            if q < 0.6:
                s.w(f"h=mix(h,{y}[{r.choice([i, i, i, i + '-1', i + '+1', f'{x}.len()-{i}', f'{x}.len()-1-{i}', f'{i}%{x}.len()'])}])")
            elif q < 0.75:
                s.w(r.choice([f'{x}.push({i})', f"let _{s.new('p')}={x}.pop()", f'{x}[{i}]={r.choice(vs)}', f'shrink(mut {x})']))
            elif q < 0.85:
                s.w(f"{r.choice(s.vars('Int', True))}={y}[{i}]+1" if s.vars('Int', True) else 'h=1')
            elif s.budget > 0 and s.loop < 2:
                s.stmt()
        s.scopes.pop()
        if c:
            s.ind -= 1
            s.w('}')

    def stmt(s):
        s.lens = getattr(s, 'lens', {})
        if s.budget > 0 and s.r.random() < 0.5:
            s.budget -= 1
            if s.r.random() < 0.2 and len(s.scopes) == 1:
                x = s.r.choice(['xs', 'ys'])
                n = s.new('len')
                s.w(f'let {n}={x}.len()')
                s.decl(n, 'Int', False)
                s.lens[x] = n
                return
            return s.chain()
        return super().stmt()


def small_inputs(seed, n):
    r = random.Random(seed * 31 + 5)
    o = []
    for j in range(n):
        p = lambda: r.randint(-3, 9) if r.random() < 0.9 else r.choice(BIG)
        o.append((p(), p(), p(), [r.randint(-4, 9) for _ in range(r.choice([0, 1, 2, 3, 4, 5, 7, 9]))], [r.randint(-4, 9) for _ in range(r.choice([0, 1, 3, 4, 6, 8]))]))
    return o


class Sums(General):

    def stmt(s):
        if s.budget > 0 and s.r.random() < 0.55:
            s.budget -= 1
            return s.sums()
        return super().stmt()


KINDS = {"general": (General, inputs), "indexes": (Indexes, small_inputs), "sums": (Sums, inputs)}


ROWS = 10


def program(kind, first, count, contain):
    make, rows = KINDS[kind]
    o = [PRE]
    for k in range(first, first + count):
        o.append(make(k).fn(f'f{k}') + '\n')
    o.append('fn call(k:Int,a:Int,b:Int,c:Int,xs:List[Int],ys:List[Int])->Int{\nmatch k{')
    for k in range(first, first + count):
        o.append(f'{k}=>f{k}(a,b,c,xs,ys)')
    o.append('_=>0\n}\n}')
    # A second place that calls each function, so that none is copied into its only caller.
    o.append('fn call2(k:Int,a:Int,b:Int,c:Int,xs:List[Int],ys:List[Int])->Int{\nmatch k{')
    for k in range(first, first + count):
        o.append(f'{k}=>f{k}(c,b,a,ys,xs)')
    o.append('_=>0\n}\n}')
    if contain:
        o.append('fn one(id:Int,k:Int,a:Int,b:Int,c:Int,xs:List[Int],ys:List[Int])!io!async{\nlet r=task.supervise(|s|{\nlet t=s.spawn(||if id%2==0{call(k,a,b,c,xs,ys)}else{call2(k,a,b,c,xs,ys)})\nmatch t.try_join(){\nok(v)=>"{v}"\nerr(e)=>"{e.message} @{e.at}"\n}\n})\nprint("{id} {r}")\n}')
    else:
        o.append('fn one(id:Int,k:Int,a:Int,b:Int,c:Int,xs:List[Int],ys:List[Int])!io{\nif id<arg(0).int(){\nreturn\n}\nprint("{id} {if id%2==0{call(k,a,b,c,xs,ys)}else{call2(k,a,b,c,xs,ys)}}")\n}')
    o.append('fn main(){')
    i = 0
    for k in range(first, first + count):
        for a, b, c, l, m in rows(k, ROWS):
            o.append(f"one({i},{k},{lit(a)},{lit(b)},{lit(c)},[{','.join(map(lit, l))}],[{','.join(map(lit, m))}])")
            i += 1
    o.append('}\n')
    return '\n'.join(o)


def run(cmd, cwd, timeout=600):
    p = subprocess.run(cmd, cwd=cwd, stdout=subprocess.PIPE, stderr=subprocess.PIPE, timeout=timeout)
    return p.returncode, p.stdout.decode("utf-8", "replace").replace("\r", ""), p.stderr.decode("utf-8", "replace").replace("\r", "")


def rows_of(text):
    """The lines `ROW RESULT` of a program."""
    out = {}
    for line in text.splitlines():
        k, _, v = line.partition(" ")
        if k.isdigit():
            out[int(k)] = v
    return out


def restarted(exe, cwd, total):
    """The rows of a program that ends at a trap: it is started again at the row after it."""
    got, first = {}, 0
    while first < total:
        code, out, err = run([exe, str(first)], cwd)
        got.update(rows_of(out))
        if code == 0:
            break
        first = max([k for k in got if k >= first], default=first - 1) + 1
        lines = err.splitlines() or [f"exit status {code}"]
        at = next((x.split(" at ")[-1] for x in lines[1:] if x.startswith("  in ") and " at " in x), "?")
        got[first] = f"{lines[0].removeprefix('error: ')} @{at}"
        first += 1
    return got


def same(want, got):
    """Whether two results are one. Of the place of a trap the line counts (the program that is started again is another file); a contained
    trap may have no place (`e.at` is empty, on the interpreter and natively alike)."""
    a = re.fullmatch(r"(.*) @(?:[^ ]*?:(\d+)(?::\d+)?)?", want)
    b = re.fullmatch(r"(.*) @(?:[^ ]*?:(\d+)(?::\d+)?)?", got or "")
    if not a or not b:
        return want == got
    return a[1] == b[1] and (a[2] is None or a[2] == b[2])


def batch(siq, work, kind, first, count, flat):
    cwd = os.path.join(work, f"{kind}{first}")
    os.makedirs(cwd, exist_ok=True)
    contain = sys.platform != "darwin" and platform.machine().lower() in ("amd64", "x86_64")
    write = lambda name, c: open(os.path.join(cwd, name), "w", encoding="utf-8", newline="\n").write(program(kind, first, count, c))
    write("p.sq", True)
    write("q.sq", False)
    code, out, err = run([siq, "run", "--no-opt", "p.sq"], cwd)
    want = rows_of(out)
    bad = []
    if code != 0 or len(want) != count * ROWS:
        return 0, 0, [f"{kind} {first}: the interpreter ends with {code} after {len(want)} rows: {err[-300:]}"]
    builds = [["--verify", "--verify-regs"], ["--no-opt"]] + ([["--flat-lists", "--verify"]] if flat else [])
    for flags in builds:
        exe = os.path.join(cwd, "p.exe")
        code, out, err = run([siq, "build", "p.sq" if contain else "q.sq", "-o", exe] + (["--contain-traps"] if contain else []) + flags, cwd)
        if code != 0:
            bad.append(f"{kind} {first} {flags}: does not build: {(out + err)[-300:]}")
            continue
        got = rows_of(run([exe], cwd)[1]) if contain else restarted(exe, cwd, len(want))
        differ = [k for k in want if not same(want[k], got.get(k))]
        if differ:
            k = differ[0]
            bad.append(f"{kind} seed {first + k // ROWS} {flags}: {len(differ)} rows differ, row {k}: {want[k]!r} on the interpreter, {got.get(k)!r}")
    if not bad:
        shutil.rmtree(cwd, ignore_errors=True)
    return len(want), sum(" @" in v for v in want.values()), bad


def main():
    if sys.argv[1:2] == ["--print"]:
        print(program(sys.argv[2], int(sys.argv[3]), int(sys.argv[4]) if len(sys.argv) > 4 else 1, True))
        return 0
    ap = argparse.ArgumentParser()
    ap.add_argument("--siq", required=True)
    ap.add_argument("--work", required=True)
    ap.add_argument("--seeds", nargs=2, type=int, default=[1, 60])
    ap.add_argument("--batch", type=int, default=20)
    ap.add_argument("--kinds", default="general,indexes,sums")
    ap.add_argument("--flat", action="store_true")
    a = ap.parse_args()
    rows = traps = 0
    bad = []
    for kind in a.kinds.split(","):
        for first in range(a.seeds[0], a.seeds[0] + a.seeds[1], a.batch):
            n, t, b = batch(os.path.abspath(a.siq), os.path.abspath(a.work), kind, first, min(a.batch, a.seeds[0] + a.seeds[1] - first), a.flat)
            rows, traps, bad = rows + n, traps + t, bad + b
            for x in b:
                print(x, flush=True)
    print(f"{rows} rows, {traps} end in a trap, {len(bad)} findings")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
