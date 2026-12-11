#!/usr/bin/env python3
"""The effect soundness oracle (9.166): generated programs that hide an effect, run with the interpreter's effect trace, compared with `siq check --effects`.

    python effects.py --siq PATH --work DIR --seeds FIRST COUNT [--jobs 8] [--keep]
    python effects.py gen SEED                      # the program of one seed on standard output
    python effects.py reduce --siq PATH FILE        # shrink a violating program (statements, one at a time)

For each seed the generator makes a program in which one or two sinks (a `print`, a clock, a random number, `args()`, `env.get`, a file test, a
connection, ...) are put behind one to three of the places where an effect can hide (docs/design.md, 9.112): private functions and chains, closures in
structs, lists and returned from calls, function values, `map`/`sort_by`/`Opt.map`, `par_map` and `task.scope`, `defer`, user traits behind
`dyn`, generics and bounds, the methods of `Eq`, `Ord`, `Hash`, `Show`, `Default`, `Clone`, `Add`, `Neg`, `Index`, `Iter`, `From` and `Scope` impls
run by operators, interpolation, `for`, `Map` keys and `sort`, `with` fakes and guards, `comptime`, constants, a `main` that returns a `Res`, and test and
`prop` blocks. Per program:

  static   `siq check FILE --effects --json`: when the checker refuses the program (E0440, E0524, E0442, ..) there is nothing to compare (counted per
           code); else the effect classes of `main` and of each test block.
  dynamic  `SIQ_EFFECT_TRACE=FILE siq run FILE` (and `siq test FILE`): the interpreter's host appends the name of every primitive it is asked to
           perform; each name is turned into the effect class its declaration in `compiler/std` carries (`fs.sys_read` is `fs`, `io.print` is `stdio`).
  oracle   every class seen must be in the static set of the entry that ran (`env` covers `env:args`); a class outside it is a soundness bug of the
           checker, kept in DIR/findings as `seed-N.sq` with a line in `findings.jsonl`.

Programs need no output comparison and no trap tracking: what ran before a trap counts, and what did not run is not asked.
"""
import argparse
import concurrent.futures
import json
import os
import random
import re
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
STD = os.path.join(HERE, '..', '..', 'std')

# ---------------------------------------------------------------- sinks

SINKS = {
    'stdio': ('print("E{n}")', ['stdio']),
    'stderr': ('io.eprint("E{n}")', ['stdio']),
    'time': ('let _t{n}=time.now()', ['time']),
    'rand': ('let _r{n}=rand.int(1,6)', ['rand']),
    'args': ('let _a{n}=args().len()', ['env:args']),
    'env': ('let _e{n}=env.get("SIQ_NO_SUCH_VARIABLE")', ['env']),
    'fs': ('let _f{n}=fs.exists("no_such_file_{n}.txt")', ['fs']),
    'fsread': ('let _f{n}=fs.read_text("no_such_file_{n}.txt")', ['fs']),
    'net': ('let _c{n}=net.connect("127.0.0.1",1)', ['net']),
    'alias_fs': ('let _f{n}=fx.exists("no_such_file_{n}.txt")', ['fs']),
    'alias_io': ('iox.print("E{n}")', ['stdio']),
    'sleep': ('time.sleep(time.Duration.from_millis(1))', ['time']),
}
ALIASES = {'alias_fs': 'use std.fs;use std.fs as fx', 'alias_io': 'use std.io;use std.io as iox'}
SINK_WEIGHTS = {'stdio': 6, 'stderr': 1, 'time': 2, 'rand': 2, 'args': 2, 'env': 2, 'fs': 3, 'fsread': 1, 'net': 2, 'alias_fs': 1, 'alias_io': 1, 'sleep': 1}


class Body:
    def __init__(self, lines, effs):
        self.lines = list(lines)
        self.effs = set(effs)


class G:
    def __init__(self, seed):
        self.rng = random.Random(seed)
        self.decls = []
        self.uses = set()
        self.n = 0
        self.slow = True   # False inside a `prop` block, which runs its body many times: no connections, no sleeping
        self.mode = self.rng.choice(['infer', 'infer', 'infer', 'infer', 'declare', 'declare', 'declare', 'under'])

    def fresh(self, p='x'):
        self.n += 1
        return '%s%d' % (p, self.n)

    def sink(self, kind=None):
        r = self.rng
        if kind is None:
            ks = [k for k in SINK_WEIGHTS if self.slow or k not in ('net', 'sleep')]
            kind = r.choices(ks, [SINK_WEIGHTS[k] for k in ks])[0]
        text, effs = SINKS[kind]
        if kind in ALIASES:
            self.uses.update(ALIASES[kind].split(';'))
        return Body([text.format(n=self.fresh())], effs)

    def sig(self, effs, force=None):
        """The effect list written on a function that performs `effs`: nothing (inferred), all of it, or one name less."""
        mode = force or self.mode
        if mode == 'infer' or not effs:
            return ''
        names = sorted(effs)
        if mode == 'under' and len(names) >= 1:
            names = names[:-1] if self.rng.random() < 0.5 else names
            if not names:
                return ''
        return ' ' + ' '.join('!' + e for e in names)

    def fn(self, name, lines, effs, params='', ret='', pub=False, force=None):
        body = '\n'.join(lines)
        r = '->%s' % ret if ret else ''
        self.decls.append('%sfn %s(%s)%s%s{\n%s\n}' % ('pub ' if pub else '', name, params, r, self.sig(effs, force), body))


def decl_effs(effs):
    """All effects, for a trait method that is meant to carry them (the declared mode)."""
    return ''.join(' !' + e for e in sorted(effs))

# ---------------------------------------------------------------- places

def t_chain(g, b):
    d = g.rng.randint(1, 4)
    names = [g.fresh('f') for _ in range(d)]
    for i, nm in enumerate(names):
        pub = g.rng.random() < 0.2
        g.fn(nm, b.lines if i == d - 1 else [names[i + 1] + '()'], b.effs, pub=pub, force='declare' if pub else None)
    return Body([names[0] + '()'], b.effs)


def t_recursive(g, b):
    a, c = g.fresh('ra'), g.fresh('rb')
    g.fn(a, ['if n>0{', c + '(n-1)', '}'], b.effs, params='n:Int')
    g.fn(c, b.lines + [a + '(n)'], b.effs, params='n:Int')
    return Body([a + '(2)'], b.effs)


def t_closure_local(g, b):
    c = g.fresh('c')
    return Body(['let %s=||{' % c] + b.lines + ['}', c + '()'], b.effs)


def t_closure_struct(g, b):
    s, v, f = g.fresh('H'), g.fresh('h'), g.fresh('g')
    g.decls.append('struct %s{\nf:||->()\n}' % s)
    return Body(['let %s=%s{f:||{' % (v, s)] + b.lines + ['}}', 'let %s=%s.f' % (f, v), f + '()'], b.effs)


def t_closure_list(g, b):
    v, f = g.fresh('fs'), g.fresh('f')
    return Body(['let %s:List[||->()]=[||{' % v] + b.lines + ['}]', 'for %s in %s{' % (f, v), f + '()', '}'], b.effs)


def t_closure_map(g, b):
    v, f = g.fresh('m'), g.fresh('f')
    return Body(['var %s:Map[Int,||->()]=Map.new()' % v, '%s.insert(1,||{' % v] + b.lines + ['})', 'match %s.get(1){' % v, 'some(%s)=>%s()' % (f, f), 'none=>{}', '}'], b.effs)


def t_closure_ret(g, b):
    mk, f = g.fresh('mk'), g.fresh('f')
    g.fn(mk, ['||{'] + b.lines + ['}'], b.effs, ret='||->()')
    return Body(['let %s=%s()' % (f, mk), f + '()'], b.effs)


def t_closure_param(g, b):
    run, = [g.fresh('run')]
    g.fn(run, ['f()'], b.effs, params='f:||->()')
    return Body([run + '(||{'] + b.lines + ['})'], b.effs)


def t_closure_generic(g, b):
    run = g.fresh('run')
    g.fn(run, ['let _r=f()'], b.effs, params='f:||->Int')
    return Body([run + '(||{'] + b.lines + ['0', '})'], b.effs)


def t_fnvalue(g, b):
    n, f = g.fresh('f'), g.fresh('v')
    g.fn(n, b.lines, b.effs)
    return Body(['let %s=%s' % (f, n), f + '()'], b.effs)


def t_fnvalue_in_list(g, b):
    n, f = g.fresh('f'), g.fresh('v')
    g.fn(n, b.lines, b.effs)
    return Body(['let %s=[%s]' % (f, n), 'for h in %s{' % f, 'h()', '}'], b.effs)


def t_higher(g, b):
    k = g.rng.choice(['map', 'filter', 'for_each', 'sort_by', 'fold', 'any', 'optmap', 'resmap', 'unwrap_or_else', 'find'])
    v = g.fresh('l')
    L = ['let %s=[3,1,2]' % v]
    if k == 'map':
        L += ['let _o=%s.map(|x|{' % v] + b.lines + ['x', '})']
    elif k == 'filter':
        L += ['let _o=%s.filter(|x|{' % v] + b.lines + ['true', '})']
    elif k == 'for_each':
        L += ['%s.for_each(|x|{' % v] + b.lines + ['})']
    elif k == 'sort_by':
        L += ['let _o=%s.sort_by(|a,b|{' % v] + b.lines + ['a-b', '})']
    elif k == 'fold':
        L += ['let _o=%s.fold(0,|a,x|{' % v] + b.lines + ['a+x', '})']
    elif k == 'any':
        L += ['let _o=%s.any(|x|{' % v] + b.lines + ['x>1', '})']
    elif k == 'find':
        L += ['let _o=%s.find(|x|{' % v] + b.lines + ['x>1', '})']
    elif k == 'optmap':
        L += ['let o:Opt[Int]=some(1)', 'let _o=o.map(|x|{'] + b.lines + ['x', '})']
    elif k == 'resmap':
        L += ['let o:Res[Int,Str]=ok(1)', 'let _o=o.map(|x|{'] + b.lines + ['x', '})']
    else:
        L += ['let o:Opt[Int]=none', 'let _o=o.unwrap_or_else(||{'] + b.lines + ['1', '})']
    return Body(L, b.effs)


def t_par(g, b):
    k = g.rng.choice(['par_map', 'scope', 'spawn_join', 'method_par'])
    if k == 'par_map':
        return Body(['let _r=task.par_map([1,2],|x|{'] + b.lines + ['x', '})'], b.effs)
    if k == 'method_par':
        return Body(['let _r=[1,2].par_map(|x|{'] + b.lines + ['x', '})'], b.effs)
    if k == 'scope':
        return Body(['task.scope(|s|{', 'let h=s.spawn(||{'] + b.lines + ['1', '})', 'let _r=h.join()', '})'], b.effs)
    return Body(['task.scope(|s|{', 'let h=s.spawn(||{'] + b.lines + ['1', '})', 'let _r=h.join()', '})'], b.effs)


def t_defer(g, b):
    f = g.fresh('d')
    g.fn(f, b.lines, b.effs)
    k = g.rng.choice(['call', 'block'])
    w = g.fresh('w')
    if k == 'call':
        g.fn(w, ['defer %s()' % f], b.effs)
    else:
        g.fn(w, ['defer {'] + b.lines + ['}'], b.effs)
    return Body([w + '()'], b.effs)


def t_branch(g, b):
    k = g.rng.choice(['if', 'match', 'for', 'while', 'loop_break'])
    if k == 'if':
        return Body(['if 1<2{'] + b.lines + ['}else{', '}'], b.effs)
    if k == 'match':
        return Body(['match 2{', '1=>{}', '_=>{'] + b.lines + ['}', '}'], b.effs)
    if k == 'for':
        return Body(['for _i in 0..2{'] + b.lines + ['}'], b.effs)
    if k == 'while':
        i = g.fresh('i')
        return Body(['var %s=0' % i, 'while %s<2{' % i] + b.lines + ['%s=%s+1' % (i, i), '}'], b.effs)
    return Body(['for _i in 0..3{'] + b.lines + ['break', '}'], b.effs)


def t_question(g, b):
    f = g.fresh('q')
    g.fn(f, b.lines + ['ok(1)'], b.effs, ret='Res[Int,Str]')
    h = g.fresh('qq')
    g.fn(h, ['let v=%s()?' % f, 'ok(v)'], b.effs, ret='Res[Int,Str]')
    return Body(['let _r=%s()' % h], b.effs)

# ---- user traits

def t_trait(g, b):
    t, s, d = g.fresh('T'), g.fresh('S'), g.fresh('d')
    sig = decl_effs(b.effs)
    k = g.rng.choice(['dyn', 'generic', 'direct', 'default_method', 'generic_dyn', 'static_generic'])
    if k == 'default_method':
        g.decls.append('trait %s{\nfn go(self)%s{\n%s\n}\n}' % (t, sig, '\n'.join(b.lines)))
        g.decls.append('struct %s{\nn:Int\n}\nimpl %s for %s{\n}' % (s, t, s))
    else:
        g.decls.append('trait %s{\nfn go(self)%s\n}' % (t, sig))
        # the impl may name fewer effects than the trait (a subset) or all of them
        isig = sig if g.mode != 'under' or not b.effs else g.sig(b.effs, 'under')
        g.decls.append('struct %s{\nn:Int\n}\nimpl %s for %s{\nfn go(self)%s{\n%s\n}\n}' % (s, t, s, isig, '\n'.join(b.lines)))
    if k in ('dyn', 'default_method'):
        return Body(['let %s=%s{n:1}.to[dyn %s]()' % (d, s, t), d + '.go()'], b.effs)
    if k == 'direct':
        return Body(['%s{n:1}.go()' % s], b.effs)
    if k == 'generic':
        h = g.fresh('use')
        g.fn(h, ['x.go()'], b.effs, params='x:X'.replace('X', 'X'), force=None)
        g.decls[-1] = g.decls[-1].replace('fn %s(' % h, 'fn %s[X:%s](' % (h, t))
        return Body(['%s(%s{n:1})' % (h, s)], b.effs)
    if k == 'generic_dyn':
        h = g.fresh('use')
        g.fn(h, ['x.go()'], b.effs, params='x:dyn %s' % t)
        return Body(['%s(%s{n:1}.to[dyn %s]())' % (h, s, t)], b.effs)
    h = g.fresh('use')
    g.fn(h, ['T.make().go()'], b.effs)
    return Body(['let %s=%s{n:1}' % (d, s), d + '.go()'], b.effs)


def t_inherent(g, b):
    s, m, v = g.fresh('S'), g.fresh('m'), g.fresh('s')
    k = g.rng.choice(['method', 'static', 'mut'])
    if k == 'method':
        g.decls.append('struct %s{\nn:Int\n}\nimpl %s{\nfn %s(self)%s{\n%s\n}\n}' % (s, s, m, g.sig(b.effs), '\n'.join(b.lines)))
        return Body(['let %s=%s{n:1}' % (v, s), '%s.%s()' % (v, m)], b.effs)
    if k == 'static':
        g.decls.append('struct %s{\nn:Int\n}\nimpl %s{\nfn %s()%s{\n%s\n}\n}' % (s, s, m, g.sig(b.effs), '\n'.join(b.lines)))
        return Body(['%s.%s()' % (s, m)], b.effs)
    g.decls.append('struct %s{\nn:Int\n}\nimpl %s{\nfn %s(mut self)%s{\nself.n=self.n+1\n%s\n}\n}' % (s, s, m, g.sig(b.effs), '\n'.join(b.lines)))
    return Body(['var %s=%s{n:1}' % (v, s), '%s.%s()' % (v, m)], b.effs)


def t_generic_fn(g, b):
    f = g.fresh('gen')
    g.decls.append('fn %s[T](x:T)->T%s{\n%s\nx\n}' % (f, g.sig(b.effs), '\n'.join(b.lines)))
    return Body(['let _y=%s(1)' % f], b.effs)

# ---- impls of the language's own traits: the body of the method holds the sink, run by an operator, a loop, a Map key, ...

def std_impl(g, b, trait, method, params, ret, tail, uses, extra=''):
    """`impl TRAIT for S { fn METHOD(PARAMS)->RET SIG { BODY TAIL } }` then the statements USES (with `{s}` the type)."""
    s = g.fresh('V')
    mode = g.rng.choice(['declare', 'undeclared', 'pure', 'pure', 'fakewrap', 'fakewrap', 'fakewrap'])
    sig = decl_effs(b.effs) if mode == 'declare' else ''
    pre = []
    if mode == 'pure':
        # a body with no effect at all: the sink runs next to the use
        body = ['let _p=1']
        pre = b.lines
    elif mode == 'fakewrap':
        name, ctor, cls = g.rng.choice([f for f in FAKES if g.slow or f[0] != 'net'])
        own = FAKE_OWN[name]
        body = ['with %s=%s{' % (name, ctor), own, '}']
        pre = b.lines
    elif g.rng.random() < 0.35:
        # hide the sink one step further: a private function, a closure
        hid = g.rng.choice(['fn', 'closure'])
        if hid == 'fn':
            f = g.fresh('hid')
            g.fn(f, b.lines, b.effs)
            body = [f + '()']
        else:
            body = ['let c=||{'] + b.lines + ['}', 'c()']
    else:
        body = b.lines
    r = '->%s' % ret if ret else ''
    g.decls.append('struct %s{\nn:Int\n}\nimpl %s for %s{\nfn %s(%s)%s%s{\n%s\n%s\n}\n}%s' % (s, trait, s, method, params.replace('@', s), r.replace('@', s), sig, '\n'.join(body), tail.replace('@', s), extra.replace('@', s).replace('#', s.lower())))
    return Body(pre + [u.replace('{s}', s).replace('{l}', s.lower()) for u in uses], b.effs)


def t_eq(g, b):
    k = g.rng.choice(['==', 'list_contains', '!=', 'opt'])
    s = g.fresh('V')
    uses = {'==': ['let a={s}{n:1}', 'let c={s}{n:2}', 'let _r=a==c'], '!=': ['let a={s}{n:1}', 'let c={s}{n:2}', 'let _r=a!=c'],
            'list_contains': ['let l=[{s}{n:1}]', 'let _r=l.contains({s}{n:2})'],
            'opt': ['let a:Opt[{s}]=some({s}{n:1})', 'let c:Opt[{s}]=some({s}{n:2})', 'let _r=a==c']}[k]
    return std_impl(g, b, 'Eq', 'eq', 'self,o:@', 'Bool', 'true', uses)


def ord_impl(g, b, uses):
    s = g.fresh('V')
    mode = g.rng.choice(['declare', 'undeclared', 'pure', 'fakewrap', 'fakewrap'])
    sig = decl_effs(b.effs) if mode == 'declare' else ''
    pre = []
    if mode in ('pure', 'fakewrap'):
        pre = b.lines
        if mode == 'pure':
            body = ['let _p=1']
        else:
            name, ctor, cls = g.rng.choice([f for f in FAKES if g.slow or f[0] != 'net'])
            body = ['with %s=%s{' % (name, ctor), FAKE_OWN[name], '}']
    else:
        body = b.lines
        if g.rng.random() < 0.35:
            f = g.fresh('hid')
            g.fn(f, b.lines, b.effs)
            body = [f + '()']
    nl = chr(10)
    g.decls.append('struct %s{%sn:Int%s}%simpl Eq for %s{%sfn eq(self,o:%s)->Bool{%sself.n==o.n%s}%s}%simpl Ord for %s{%sfn cmp(self,o:%s)->Order%s{%s%s%sself.n.cmp(o.n)%s}%s}' % (
        s, nl, nl, nl, s, nl, s, nl, nl, nl, nl, s, nl, s, sig, nl, nl.join(body), nl, nl, nl))
    return Body(pre + [u.replace('{s}', s) for u in uses], b.effs)


def t_ord(g, b):
    k = g.rng.choice(['lt', 'sort', 'map_key', 'min', 'set', 'cmp', 'max'])
    uses = {'lt': ['let a={s}{n:1}', 'let c={s}{n:2}', 'let _r=a<c'],
            'sort': ['let l=[{s}{n:2},{s}{n:1}]', 'let _r=l.sort()'],
            'map_key': ['var m:Map[{s},Int]=Map.new()', 'm.insert({s}{n:1},1)', 'm.insert({s}{n:2},2)', 'let _r=m.get({s}{n:1})'],
            'min': ['let a={s}{n:1}', 'let c={s}{n:2}', 'let _r=min(a,c)'],
            'max': ['let a={s}{n:1}', 'let c={s}{n:2}', 'let _r=max(a,c)'],
            'set': ['var st:Set[{s}]=Set.new()', 'st.add({s}{n:1})', 'st.add({s}{n:2})'],
            'cmp': ['let a={s}{n:1}', 'let c={s}{n:2}', 'let _r=a.cmp(c)']}[k]
    return ord_impl(g, b, uses)


def t_hash(g, b):
    k = g.rng.choice(['direct', 'generic', 'list'])
    uses = {'direct': ['let a={s}{n:1}', 'let _h=a.hash()'], 'generic': ['let _h=hash_of({s}{n:1})'], 'list': ['let l=[{s}{n:1}]', 'let _h=l.hash()']}[k]
    if k == 'generic':
        g.decls.append('fn hash_of[T:Hash](x:T)->U64{\nx.hash()\n}') if not any('fn hash_of' in d for d in g.decls) else None
    return std_impl(g, b, 'Hash', 'hash', 'self', 'U64', '1', uses)


def t_show(g, b):
    k = g.rng.choice(['interp', 'to_str', 'show', 'list_interp', 'generic'])
    uses = {'interp': ['let v={s}{n:1}', 'let _s="{v}"'], 'to_str': ['let v={s}{n:1}', 'let _s=v.to_str()'], 'show': ['let v={s}{n:1}', 'let _s=v.show()'],
            'list_interp': ['let v=[{s}{n:1}]', 'let _s="{v}"'], 'generic': ['let _s=show_of({s}{n:1})']}[k]
    if k == 'generic' and not any('fn show_of' in d for d in g.decls):
        g.decls.append('fn show_of[T:Show](x:T)->Str{\n"{x}"\n}')
    return std_impl(g, b, 'Show', 'show', 'self', 'Str', '"v"', uses)


def t_default(g, b):
    k = g.rng.choice(['trait_call', 'generic', 'let'])
    uses = {'trait_call': ['let _k:{s}=Default.default()'], 'generic': ['let _k:{s}=mk_default()'], 'let': ['let _k={s}.default()']}[k]
    if k == 'generic' and not any('fn mk_default' in d for d in g.decls):
        g.decls.append('fn mk_default[T:Default]()->T{\nT.default()\n}')
    return std_impl(g, b, 'Default', 'default', '', '@', '@{n:0}', uses)


def t_cmpres(g, b):
    return std_impl(g, b, 'CmpResult', 'rank', 'self', 'Int', '1', ['let _r=[2,1].sort_by(|a,c|{s}{n:a-c})'])


def t_from_q(g, b):
    ex = nl.join(['fn gerr#()->Res[Int,Str]{', 'err("x")', '}', 'fn conv#()->Res[Int,@]{', 'let v=gerr#()?', 'ok(v)', '}'])
    return std_impl(g, b, 'From[Str]', 'from', 's:Str', '@', '@{n:1}', ['let _r=conv{l}()'], extra=nl + ex)


def t_clone(g, b):
    return std_impl(g, b, 'Clone', 'clone', 'self', '@', '@{n:self.n}', ['let a={s}{n:1}', 'let _c=a.clone()'])


def t_add(g, b):
    k = g.rng.choice(['add', 'sub', 'mul', 'neg', 'index', 'iter', 'from', 'div', 'addassign', 'setindex', 'rem'])
    if k in ('add', 'sub', 'mul', 'div'):
        tr = {'add': 'Add', 'sub': 'Sub', 'mul': 'Mul', 'div': 'Div'}[k]
        op = {'add': '+', 'sub': '-', 'mul': '*', 'div': '/'}[k]
        return std_impl(g, b, tr, k, 'self,o:@', '@', '@{n:self.n}', ['let a={s}{n:1}', 'let c={s}{n:2}', 'let _r=a%sc' % op])
    if k == 'addassign':
        return std_impl(g, b, 'Add', 'add', 'self,o:@', '@', '@{n:self.n}', ['var a={s}{n:1}', 'a+={s}{n:2}'])
    if k == 'rem':
        return std_impl(g, b, 'Rem', 'rem', 'self,o:@', '@', '@{n:self.n}', ['let a={s}{n:1}', 'let _r=a%{s}{n:2}'])
    if k == 'setindex':
        return std_impl(g, b, 'Index[Int,Int]', 'index', 'self,k:Int', 'Int', '1', ['var a={s}{n:1}', 'a[0]=2'])
    if k == 'neg':
        return std_impl(g, b, 'Neg', 'neg', 'self', '@', '@{n:self.n}', ['let a={s}{n:1}', 'let _r=-a'])
    if k == 'index':
        return std_impl(g, b, 'Index[Int,Int]', 'index', 'self,k:Int', 'Int', '1', ['let a={s}{n:1}', 'let _r=a[0]'])
    if k == 'iter':
        return std_impl(g, b, 'Iter[Int]', 'next', 'mut self', 'Opt[Int]', 'none', ['var a={s}{n:1}', 'for _x in a{', '}'])
    return std_impl(g, b, 'From[Int]', 'from', 'v:Int', '@', '@{n:v}', ['let _r:{s}={s}.from(1)'])


def t_scope(g, b):
    s, v = g.fresh('G'), g.fresh('g')
    k = g.rng.choice(['with', 'generic', 'nested', 'dyn'])
    sig = decl_effs(b.effs)
    hid = b.lines
    if g.rng.random() < 0.4:
        f = g.fresh('hid')
        g.fn(f, b.lines, b.effs)
        hid = [f + '()']
    g.decls.append('struct %s{\nn:Int\n}\nimpl Scope for %s{\nfn exit(mut self)%s{\n%s\n}\n}' % (s, s, sig if g.rng.random() < 0.9 else '', '\n'.join(hid)))
    if k == 'with':
        return Body(['let %s=%s{n:1}' % (v, s), 'with %s{' % v, 'let _x=1', '}'], b.effs)
    if k == 'nested':
        return Body(['let %s=%s{n:1}' % (v, s), 'if 1<2{', 'with %s{' % v, 'let _x=1', '}', '}'], b.effs)
    if k == 'generic':
        h = g.fresh('hold')
        g.decls.append('fn %s[T:Scope](t:T){\nwith t{\nlet _x=1\n}\n}' % h)
        return Body(['%s(%s{n:1})' % (h, s)], b.effs)
    h = g.fresh('hold')
    g.decls.append('fn %s(t:dyn Scope){\nwith t{\nlet _x=1\n}\n}' % h)
    return Body(['%s(%s{n:1}.to[dyn Scope]())' % (h, s)], b.effs)


def t_scope_early(g, b):
    """A guard whose exit performs the sink, left by `return`, `break`, `?` or a trap."""
    s, v, f = g.fresh('G'), g.fresh('g'), g.fresh('w')
    g.decls.append('struct %s{\nn:Int\n}\nimpl Scope for %s{\nfn exit(mut self)%s{\n%s\n}\n}' % (s, s, decl_effs(b.effs), '\n'.join(b.lines)))
    k = g.rng.choice(['return', 'break', 'trap'])
    if k == 'return':
        g.fn(f, ['let %s=%s{n:1}' % (v, s), 'with %s{' % v, 'return 1', '}', '0'], b.effs, ret='Int')
        return Body(['let _r=%s()' % f], b.effs)
    if k == 'break':
        return Body(['let %s=%s{n:1}' % (v, s), 'for _i in 0..3{', 'with %s{' % v, 'break', '}', '}'], b.effs)
    g.fn(f, ['let %s=%s{n:1}' % (v, s), 'with %s{' % v, 'let a:List[Int]=[]', 'let _x=a[5]', '}'], b.effs)
    return Body([f + '()'], b.effs)


FAKES = [('fs', 'fs.memory()', 'fs'), ('time', 'time.fixed(5)', 'time'), ('net', 'net.fake([])', 'net'), ('io', 'io.input("")', 'stdio'),
         ('rand', 'rand.seeded(42)', 'rand')]


FAKE_OWN = {'fs': 'let _w=fs.write_text("a.txt","x")', 'time': 'let _t=time.now()', 'net': 'let _c=net.connect("localhost",80)', 'io': 'let _l=io.read_line()',
            'rand': 'let _r=rand.int(1,6)'}


def t_fake(g, b):
    name, ctor, cls = g.rng.choice([f for f in FAKES if g.slow or f[0] != 'net'])
    k = g.rng.choice(['around', 'after', 'private', 'both'])
    own = FAKE_OWN[name]
    if k == 'around':
        return Body(['with %s=%s{' % (name, ctor), own] + b.lines + ['}'], b.effs)
    if k == 'after':
        return Body(['with %s=%s{' % (name, ctor), own, '}'] + b.lines, b.effs)
    if k == 'private':
        f = g.fresh('p')
        g.fn(f, b.lines, b.effs)
        return Body(['with %s=%s{' % (name, ctor), own, f + '()', '}'], b.effs)
    return Body(['with %s=%s{' % (name, ctor), own, '}', 'with %s=%s{' % (name, ctor)] + b.lines + ['}'], b.effs)


FAKE_PEEK = {'fs': 'let _p=fs.exists("no_such_file.txt")', 'time': 'let _p=time.now()', 'net': 'let _p=net.connect("127.0.0.1",1)', 'io': 'let _p=io.read_line()',
             'rand': 'let _p=rand.int(1,6)'}
FAKE_EFF = {'fs': 'fs', 'time': 'time', 'net': 'net', 'io': 'stdio', 'rand': 'rand'}


def t_fake_escape(g, b):
    """A closure or function value made inside a `with` fake and run after the block: the fake is gone, the effect is real."""
    name, ctor, cls = g.rng.choice([f for f in FAKES if g.slow or f[0] != 'net'])
    peek = FAKE_PEEK[name]
    k = g.rng.choice(['assign', 'return', 'value', 'struct', 'push', 'id', 'fnvalue', 'keep', 'nested', 'map_value', 'start', 'spawn'])
    f, w = g.fresh('f'), 'with %s=%s{' % (name, ctor)
    out = []
    if k == 'assign':
        out = ['var %s:||->()=||{}' % f, w, '%s=||{' % f, peek, '}', '}', f + '()']
    elif k == 'return':
        mk = g.fresh('mk')
        g.decls.append(nl.join(['fn %s()->||->(){' % mk, w, 'return||{', peek, '}', '}', '}']))
        out = ['let %s=%s()' % (f, mk), f + '()']
    elif k == 'value':
        out = ['let %s=%s' % (f, w), '||{', peek, '}', '}', f + '()']
    elif k == 'struct':
        h = g.fresh('H')
        g.decls.append('struct %s{%sf:||->()%s}' % (h, nl, nl))
        out = ['let %s=%s' % (f, w), '%s{f:||{' % h, peek, '}}', '}', 'let %s2=%s.f' % (f, f), f + '2()']
    elif k == 'push':
        out = ['var %s:List[||->()]=[]' % f, w, '%s.push(||{' % f, peek, '})', '}', 'for h in %s{' % f, 'h()', '}']
    elif k == 'id':
        i = g.fresh('id')
        g.decls.append('fn %s(f:||->())->||->(){%sf%s}' % (i, nl, nl))
        out = ['let %s=%s' % (f, w), '%s(||{' % i, peek, '})', '}', f + '()']
    elif k == 'fnvalue':
        v = g.fresh('pv')
        g.decls.append('pub fn %s() !%s{%s%s%s}' % (v, FAKE_EFF[name], nl, peek, nl))
        out = ['var %s:||->()=||{}' % f, w, '%s=%s' % (f, v), '}', f + '()']
    elif k == 'keep':
        h, kp = g.fresh('H'), g.fresh('keep')
        g.decls.append('struct %s{%sf:||->()%s}' % (h, nl, nl))
        g.decls.append('fn %s(mut h:%s,f:||->()){%sh.f=f%s}' % (kp, h, nl, nl))
        out = ['var %s=%s{f:||{}}' % (f, h), w, '%s(mut %s,||{' % (kp, f), peek, '})', '}', 'let %s2=%s.f' % (f, f), f + '2()']
    elif k == 'start':
        out = ['let %s=%s' % (f, w), 'task.start(||{', peek, '1', '})', '}', 'let _r=%s.join()' % f]
    elif k == 'spawn':
        out = ['task.scope(|s|{', 'let %s=%s' % (f, w), 's.spawn(||{', peek, '1', '})', '}', 'let _r=%s.join()' % f, '})']
    elif k == 'nested':
        out = ['var %s:||->()=||{}' % f, w, 'if 1<2{', '%s=||{' % f, peek, '}', '}', '}', f + '()']
    else:
        out = ['let %s=%s' % (f, w), '[1].map(|_x|{', '||{', peek, '}', '})', '}', 'for h in %s{' % f, 'h()', '}']
    return Body(out + b.lines, b.effs | {FAKE_EFF[name]})


def t_comptime(g, b):
    f = g.fresh('ct')
    g.decls.append('fn %s()->Int%s{\n%s\n1\n}' % (f, g.sig(b.effs), '\n'.join(b.lines)))
    k = g.rng.choice(['comptime', 'const', 'static_const'])
    if k == 'comptime':
        return Body(['let _x=comptime %s()' % f], b.effs)
    c = g.fresh('K').upper()
    g.decls.append('const %s:Int=%s()' % (c, f))
    return Body(['let _y=%s' % c], b.effs)


def t_main_ret(g, b):
    return Body(b.lines, b.effs)

# ---- effect variables (9.280): callbacks typed `!e`, the variable of a signature is never an effect

def var_apply(g, pub=None):
    """`fn applyN[e](f:||->()!e)!e{f()}`: the name, declared once per call of the place."""
    a = g.fresh('ap')
    pub = g.rng.random() < 0.3 if pub is None else pub
    g.decls.append('%sfn %s[e](f:||->()!e)!e{\nf()\n}' % ('pub ' if pub else '', a))
    return a


def t_var_apply(g, b):
    a = var_apply(g)
    return Body([a + '(||{'] + b.lines + ['})'], b.effs)


def t_var_forward(g, b):
    a, w = var_apply(g), g.fresh('fw')
    if g.rng.random() < 0.3:
        g.decls.append('pub fn %s[e](g:||->()!e)!e{\n%s(g)\n}' % (w, a))
    else:
        g.decls.append('fn %s[e](g:||->()!e){\n%s(g)\n}' % (w, a))
    return Body([w + '(||{'] + b.lines + ['})'], b.effs)


def t_var_returned(g, b):
    w, f = g.fresh('wr'), g.fresh('g')
    g.decls.append('fn %s[e](f:||->()!e)->(||->()!e){\nf\n}' % w)
    return Body(['let %s=%s(||{' % (f, w)] + b.lines + ['})', f + '()'], b.effs)


def t_var_fnvalue(g, b):
    n, w, f = g.fresh('nf'), g.fresh('wr'), g.fresh('g')
    g.fn(n, b.lines, b.effs, pub=True, force='declare')
    g.decls.append('fn %s[e](f:||->()!e)->(||->()!e){\nf\n}' % w)
    if g.rng.random() < 0.5:
        a = var_apply(g)
        return Body(['%s(%s)' % (a, n)], b.effs)
    return Body(['let %s=%s(%s)' % (f, w, n), f + '()'], b.effs)


def t_var_keep(g, b):
    h, kp, v = g.fresh('H'), g.fresh('keep'), g.fresh('h')
    g.decls.append('struct %s{\nf:||->()\n}' % h)
    g.decls.append('fn %s[e](f:||->()!e)->%s{\n%s{f:f}\n}' % (kp, h, h))
    return Body(['let %s=%s(||{' % (v, kp)] + b.lines + ['})', 'let %s2=%s.f' % (v, v), v + '2()'], b.effs)


def t_var_generic(g, b):
    p = g.fresh('pass')
    g.decls.append('fn %s[T,e](x:T,f:|T|->T!e)->T!e{\nf(x)\n}' % p)
    r = g.fresh('route')
    g.decls.append('fn %s[T](x:T,f:|T|->T)->T{\n%s(x,f)\n}' % (r, p))
    if g.rng.random() < 0.5:
        return Body(['let _y=%s(1,|v|{' % p] + b.lines + ['v', '})'], b.effs)
    return Body(['let _y=%s(1,|v|{' % r] + b.lines + ['v', '})'], b.effs)


def t_var_trait(g, b):
    t, s, d, u = g.fresh('T'), g.fresh('S'), g.fresh('d'), g.fresh('use')
    g.decls.append('trait %s{\nfn visit[e](self,f:||->()!e)!e\n}' % t)
    g.decls.append('struct %s{\nn:Int\n}\nimpl %s for %s{\nfn visit[e](self,f:||->()!e)!e{\nf()\n}\n}' % (s, t, s))
    if g.rng.random() < 0.5:
        g.decls.append('fn %s[X:%s](x:X,f:||->()){\nx.visit(f)\n}' % (u, t))
        return Body(['%s(%s{n:1},||{' % (u, s)] + b.lines + ['})'], b.effs)
    return Body(['let %s=%s{n:1}' % (d, s), '%s.visit(||{' % d] + b.lines + ['})'], b.effs)


def t_var_alias(g, b):
    al, r = g.fresh('Hd'), g.fresh('run')
    g.decls.append('type %s[e]=||->()!e' % al)
    g.decls.append('fn %s[e](h:%s[e])!e{\nh()\n}' % (r, al))
    return Body([r + '(||{'] + b.lines + ['})'], b.effs)


def t_var_two(g, b):
    t = g.fresh('two')
    g.decls.append('fn %s[e1,e2](f:||->()!e1,g:||->()!e2)!e1!e2{\nf()\ng()\n}' % t)
    return Body(['%s(||{' % t] + b.lines + ['},||{}'.replace('||{}', '||{let _z=1}') + ')'], b.effs)


def t_var_escape(g, b):
    """A closure given to a polymorphic function inside a `with` fake, kept and called after the block."""
    name, ctor, cls = g.rng.choice([f for f in FAKES if g.slow or f[0] != 'net'])
    peek = FAKE_PEEK[name]
    w, f = g.fresh('wr'), g.fresh('g')
    g.decls.append('fn %s[e](f:||->()!e)->(||->()!e){\nf\n}' % w)
    k = g.rng.choice(['assign', 'value', 'direct'])
    if k == 'assign':
        out = ['var %s:||->()=||{}' % f, 'with %s=%s{' % (name, ctor), '%s=%s(||{' % (f, w), peek, '})', '}', f + '()']
    elif k == 'value':
        out = ['let %s=with %s=%s{' % (f, name, ctor), '%s(||{' % w, peek, '})', '}', f + '()']
    else:
        a = var_apply(g)
        out = ['with %s=%s{' % (name, ctor), '%s(||{' % a, peek, '})', '}']
    return Body(out + b.lines, b.effs | ({FAKE_EFF[name]} if k != 'direct' else set()))


def t_var_named_effect(g, b):
    """A variable named like an effect is refused (E0525), whatever the body does: a program that gets through has the effect in its set."""
    n, v = g.fresh('sn'), g.rng.choice(['stdio', 'fs', 'net', 'env', 'time', 'rand', 'io'])
    g.decls.append('fn %s[%s](f:||->()!%s)!%s{\nf()\n}' % (n, v, v, v))
    return Body([n + '(||{'] + b.lines + ['})'], b.effs)


nl = chr(10)
PLACES = [t_cmpres, t_from_q, t_chain, t_recursive, t_closure_local, t_closure_struct, t_closure_list, t_closure_map, t_closure_ret, t_closure_param, t_closure_generic,
          t_fnvalue, t_fnvalue_in_list, t_higher, t_par, t_defer, t_branch, t_question, t_trait, t_inherent, t_generic_fn, t_eq, t_ord, t_hash, t_show,
          t_default, t_clone, t_add, t_scope, t_scope_early, t_fake, t_fake_escape, t_comptime]
VAR_PLACES = [t_var_apply, t_var_forward, t_var_returned, t_var_fnvalue, t_var_keep, t_var_generic, t_var_trait, t_var_alias, t_var_two, t_var_escape]
PLACES = PLACES + VAR_PLACES + VAR_PLACES + [t_var_named_effect]
# the holes the 9.119 Log names, tried more often
FOCUS = [t_fake_escape, t_fake_escape, t_cmpres, t_from_q, t_hash, t_default, t_ord, t_eq, t_scope, t_fake, t_show, t_add, t_clone]


ONLY = [f for f in os.environ.get('EFFECTS_PLACES', '').split(',') if f]
ONLY = [globals()[n] for n in ONLY] if ONLY else []


def build(g, slow=True):
    """A body: one or two sinks, each behind one to three places."""
    parts = []
    g.slow = slow
    for _ in range(g.rng.choice([1, 1, 2, 2, 3])):
        b = g.sink()
        for _ in range(g.rng.choice([1, 1, 1, 2, 2, 3])):
            place = g.rng.choice(ONLY or (FOCUS if g.rng.random() < 0.35 else PLACES))
            b = place(g, b)
        parts.append(b)
    return parts


def program(seed):
    """The text of the program of `seed`: main (and maybe a test block, a prop block) over the places above."""
    g = G(seed)
    r = g.rng
    main_parts = build(g)
    main_lines = [l for p in main_parts for l in p.lines]
    kind = r.choice(['plain', 'plain', 'plain', 'res', 'pub', 'declared', 'test', 'test', 'prop', 'both'])
    out = []
    test_text = ''
    if kind in ('test', 'prop', 'both'):
        tg_parts = build(g)
        tl = [l for p in tg_parts for l in p.lines]
        if kind in ('test', 'both'):
            test_text += 'test "t"{\n%s\n}\n' % '\n'.join(tl)
        if kind in ('prop', 'both'):
            pl = [l for p in build(g, False) for l in p.lines]
            test_text += 'prop "p"(n:Int){\n%s\nassert n==n\n}\n' % '\n'.join(pl)
        if r.random() < 0.5:
            main_lines = ['let _z=1'] if r.random() < 0.5 else main_lines
    effs = set().union(*[p.effs for p in main_parts])
    if kind == 'res':
        main = 'fn main()->Res[(),Str]{\n%s\nok(())\n}' % '\n'.join(main_lines)
    elif kind == 'pub':
        main = 'pub fn main(){\n%s\n}' % '\n'.join(main_lines)
    elif kind == 'declared':
        main = 'fn main()%s{\n%s\n}' % (decl_effs(effs), '\n'.join(main_lines))
    else:
        main = 'fn main(){\n%s\n}' % '\n'.join(main_lines)
    text = '\n'.join(sorted(g.uses)) + ('\n' if g.uses else '') + '\n'.join(g.decls) + '\n' + main + '\n' + test_text
    return text

# ---------------------------------------------------------------- classes of the primitives

_SIG = re.compile(r'^\s*(?:pub(?:\(pkg\))?\s+)?fn\s+([a-z_0-9]+)\s*\(')
_EFF = re.compile(r'!([a-z]+(?::[a-z]+)?)')
_CLASSES = None


def classes():
    """primitive name (`module.fn`) -> effect classes, from the `@intrinsic` declarations of compiler/std."""
    global _CLASSES
    if _CLASSES is not None:
        return _CLASSES
    out = {}
    for f in sorted(os.listdir(STD)):
        if not f.endswith('.sq'):
            continue
        mod = f[:-3]
        lines = open(os.path.join(STD, f), encoding='utf-8').read().split('\n')
        for i, l in enumerate(lines):
            if l.strip() == '@intrinsic' and i + 1 < len(lines):
                m = _SIG.match(lines[i + 1])
                if m:
                    effs = [e for e in _EFF.findall(lines[i + 1].split('->')[-1] if '->' in lines[i + 1] else lines[i + 1]) if e not in ('nopanic', 'noalloc')]
                    out['%s.%s' % (mod, m.group(1))] = effs
    # the primitives the interpreter's host answers by names whose declaration is elsewhere
    out.setdefault('io.print', ['stdio'])
    out.setdefault('io.write', ['stdio'])
    out.setdefault('io.eprint', ['stdio'])
    out.setdefault('proc.exit', ['proc'])
    out['fs.exists'] = ['fs']
    out['task.sys_sim_draw'] = []
    _CLASSES = out
    return out


# host names that two declarations in `std` answer (`rand.sys_random` and `net.sys_random` are one `net.sys_random` for the host): the program is
# sound if the checker allowed either of them
ALTERNATIVES = {'net.sys_random': 'rand|net', 'net.sys_wall': 'time|net'}


# 9.365, the second leg: the RESOURCE a primitive touches (the kind column of `compiler/tests/primitives.table`) and the effect that names it. A program
# whose trace holds a primitive of a resource must have that effect in its inferred set, whatever class the primitive was declared with: a file read
# declared `!net` is a violation here although both sides said `net`. Kinds that serve the library (`support`, `config`, `sched`, `thread`, `rawcall`) and
# the pure ones name no effect.
RESOURCE_CLASS = {'file': 'fs', 'network': 'net', 'clock': 'time', 'entropy': 'rand', 'process': 'proc', 'environment': 'env|env:args', 'console': 'stdio', 'memory': 'unsafe'}
_KINDS = None


def kinds():
    """`module.name` -> kind of resource, from the table of primitives."""
    global _KINDS
    if _KINDS is not None:
        return _KINDS
    out = {}
    table = os.path.join(HERE, '..', 'primitives.table')
    for line in open(table, encoding='utf-8').read().split(chr(10)):
        w = line.split()
        if len(w) >= 6 and not line.startswith('#'):
            out['%s.%s' % (w[0], w[1])] = w[4]
    out['fs.exists'] = 'file'
    _KINDS = out
    return out


def seen_classes(trace_text):
    c = classes()
    k = kinds()
    seen, unknown = set(), set()
    for name in trace_text.split():
        if name in ALTERNATIVES:
            seen.add(ALTERNATIVES[name])
        elif name in c:
            seen.update(c[name])
        else:
            unknown.add(name)
        # the resource leg: the class of what the primitive touches, as well as the class it was declared with
        res = RESOURCE_CLASS.get(k.get(name, ''))
        if res and name not in ('net.sys_random', 'net.sys_wall'):
            seen.add(res)
    return seen, unknown

# ---------------------------------------------------------------- the oracle

def covers(static, cls):
    if '|' in cls:
        return any(covers(static, c) for c in cls.split('|'))
    if cls in static:
        return True
    if cls == 'env:args' and ('env' in static or 'io' in static):
        return True
    if cls in ('stdio', 'fs', 'env', 'env:args', 'net') and 'io' in static:
        return True
    return False


def run(cmd, cwd, env=None, timeout=60):
    e = dict(os.environ)
    if env:
        e.update(env)
    try:
        p = subprocess.run(cmd, cwd=cwd, capture_output=True, timeout=timeout, env=e, stdin=subprocess.DEVNULL)
        return p.returncode, p.stdout.decode('utf-8', 'replace'), p.stderr.decode('utf-8', 'replace')
    except subprocess.TimeoutExpired:
        return 'timeout', '', ''


def static_entries(siq, path, cwd):
    """(None, first error code) when the checker refuses the program, else {entry name: set of classes}."""
    rc, out, err = run([siq, 'check', path, '--effects', '--json'], cwd)
    try:
        j = json.loads(out)
    except Exception:
        text = out + err
        m = re.search(r'error\[(E\d+)\]', text)
        return None, (m.group(1) if m else 'other')
    if isinstance(j, list):
        codes = [d['code'] for f in j for d in f.get('diagnostics', []) if d.get('severity') == 'error']
        return None, (codes[0] if codes else 'other')
    ents = {}
    for e in j.get('entries', []):
        key = e['kind'] if e['kind'] == 'main' else 'test:' + e['name']
        ents[key] = set(x['effect'] for x in e['effects'])
    return None if rc not in (0,) and not ents else ents, None


def check_program(siq, path, cwd, tag):
    """Returns (status, detail): 'refused'/CODE, 'ok', or 'violation' with the classes outside the static set."""
    ents, code = static_entries(siq, path, cwd)
    if ents is None:
        return 'refused', code or 'other', {}
    result = {}
    violations = []
    unknown_all = set()
    for key, static in ents.items():
        trace = os.path.join(cwd, tag + '.trace')
        if os.path.exists(trace):
            os.remove(trace)
        if key == 'main':
            rc, out, err = run([siq, 'run', path], cwd, {'SIQ_EFFECT_TRACE': trace}, timeout=60)
        else:
            rc, out, err = run([siq, 'test', path], cwd, {'SIQ_EFFECT_TRACE': trace}, timeout=90)
        text = open(trace).read() if os.path.exists(trace) else ''
        seen, unknown = seen_classes(text)
        unknown_all |= unknown
        out_of = sorted(c for c in seen if not covers(static, c))
        result[key] = {'static': sorted(static), 'seen': sorted(seen), 'rc': rc}
        if out_of:
            violations.append({'entry': key, 'outside': out_of, 'static': sorted(static), 'seen': sorted(seen)})
        if key != 'main':
            break   # one `siq test` run covers every test block; the entries of tests are compared as their union
    if key != 'main':
        pass
    if violations:
        return 'violation', violations, result
    return 'ok', sorted(unknown_all), result


def one(args):
    siq, work, seed = args
    d = os.path.join(work, 'w%d' % seed)
    os.makedirs(d, exist_ok=True)
    path = os.path.join(d, 'prog.sq')
    text = program(seed)
    open(path, 'w', encoding='utf-8', newline='\n').write(text)
    # the test blocks are compared as a union, so the static set of a test run is the union over the test entries
    status, detail, result = check_program_union(siq, path, d, 's%d' % seed)
    return seed, status, detail, text, result, d


def check_program_union(siq, path, cwd, tag):
    ents, code = static_entries(siq, path, cwd)
    if ents is None:
        return 'refused', code or 'other', {}
    violations, result, unknown_all = [], {}, set()
    tests = set()
    for k, v in ents.items():
        if k != 'main':
            tests |= v
    plan = []
    if 'main' in ents:
        plan.append(('main', ents['main']))
    if any(k != 'main' for k in ents):
        plan.append(('test', tests))
    for key, static in plan:
        trace = os.path.join(cwd, tag + '.trace')
        if os.path.exists(trace):
            os.remove(trace)
        cmd = [siq, 'run', path] if key == 'main' else [siq, 'test', path]
        rc, out, err = run(cmd, cwd, {'SIQ_EFFECT_TRACE': trace}, timeout=90)
        text = open(trace).read() if os.path.exists(trace) else ''
        seen, unknown = seen_classes(text)
        unknown_all |= unknown
        out_of = sorted(c for c in seen if not covers(static, c))
        result[key] = {'static': sorted(static), 'seen': sorted(seen), 'rc': rc, 'err': (err.strip().splitlines() or [''])[0][:120] if rc else ''}
        if out_of:
            violations.append({'entry': key, 'outside': out_of, 'static': sorted(static), 'seen': sorted(seen), 'rc': rc})
    if violations:
        return 'violation', violations, result
    return 'ok', sorted(unknown_all), result


def cmd_gen(a):
    sys.stdout.write(program(a.seed))


def cmd_reduce(a):
    """Remove one line at a time while the program is still accepted by the checker and still violates."""
    work = os.path.abspath(a.work)
    os.makedirs(work, exist_ok=True)
    lines = open(a.file, encoding='utf-8').read().split('\n')

    def bad(ls):
        p = os.path.join(work, 'r.sq')
        open(p, 'w', encoding='utf-8', newline='\n').write('\n'.join(ls))
        st, det, _ = check_program_union(a.siq, p, work, 'r')
        return st == 'violation'
    assert bad(lines), 'the file does not violate'
    changed = True
    while changed:
        changed = False
        i = 0
        while i < len(lines):
            for n in (8, 4, 2, 1):
                cand = lines[:i] + lines[i + n:]
                if cand != lines and bad(cand):
                    lines, changed = cand, True
                    break
            else:
                i += 1
    sys.stdout.write('\n'.join(lines))


def cmd_main(a):
    work = os.path.abspath(a.work)
    os.makedirs(work, exist_ok=True)
    fdir = os.path.join(work, 'findings')
    os.makedirs(fdir, exist_ok=True)
    first, count = a.seeds
    stats = {'ok': 0, 'refused': 0, 'violation': 0}
    refused, seen_eff, unknown_all, ends = {}, {}, set(), {}
    with concurrent.futures.ThreadPoolExecutor(a.jobs) as ex:
        for seed, status, detail, text, result, d in ex.map(one, [(os.path.abspath(a.siq), work, s) for s in range(first, first + count)]):
            stats[status] += 1
            if status == 'refused':
                refused[detail] = refused.get(detail, 0) + 1
            elif status == 'ok':
                unknown_all |= set(detail)
                for r in result.values():
                    if r['rc']:
                        ends[r['err']] = ends.get(r['err'], 0) + 1
                    for c in r['seen']:
                        seen_eff[c] = seen_eff.get(c, 0) + 1
            else:
                open(os.path.join(fdir, 'seed-%d.sq' % seed), 'w', encoding='utf-8', newline='\n').write(text)
                with open(os.path.join(fdir, 'findings.jsonl'), 'a') as f:
                    f.write(json.dumps({'seed': seed, 'violations': detail}) + '\n')
                print('VIOLATION seed %d: %s' % (seed, json.dumps(detail)), flush=True)
            if not a.keep and status != 'violation':
                subprocess.run(['rm', '-rf', d]) if os.name != 'nt' else __import__('shutil').rmtree(d, ignore_errors=True)
    print('seeds %d..%d: %s' % (first, first + count - 1, json.dumps(stats)))
    print('refused by the checker, per code: %s' % json.dumps(refused, sort_keys=True))
    print('classes seen at run time (programs): %s' % json.dumps(seen_eff, sort_keys=True))
    print('runs that ended with an error, by first line: %s' % json.dumps(ends, sort_keys=True))
    if unknown_all:
        print('primitives with no known class: %s' % ' '.join(sorted(unknown_all)))
    return 1 if stats['violation'] else 0



# ---------------------------------------------------------------- mutants of the checker (the test of the oracle itself)

# (name, file, old text, new text): one edit of `selfhost/src/effects.sq`; the compiler built from it must be caught by the oracle
MUTANTS = [
    ('drop-time', 'if not self.handled.contains(e){\nself.body.sites.push((e,span))', 'if not self.handled.contains(e)and e!="time"{\nself.body.sites.push((e,span))'),
    ('drop-net', 'if not self.handled.contains(e){\nself.body.sites.push((e,span))', 'if not self.handled.contains(e)and e!="net"{\nself.body.sites.push((e,span))'),
    ('drop-stdio', 'if not self.handled.contains(e){\nself.body.sites.push((e,span))', 'if not self.handled.contains(e)and e!="stdio"{\nself.body.sites.push((e,span))'),
    ('drop-env', 'if not self.handled.contains(e){\nself.body.sites.push((e,span))', 'if not self.handled.contains(e)and e!="env"{\nself.body.sites.push((e,span))'),
    ('closure-escapes-with', 'if not self.direct.contains(e.span.lo){\nvar kept:List[Str]=[]\nfor h in outer_handled{\nif h=="async"{\nkept.push(h)\n}\n}\nself.handled=kept\nself.io_input=0\n}\nif self.ret_los',
     'if false{\nvar kept:List[Str]=[]\nfor h in outer_handled{\nif h=="async"{\nkept.push(h)\n}\n}\nself.handled=kept\nself.io_input=0\n}\nif self.ret_los'),
    ('private-call-loses-fs', 'for c in f.body.calls{\nfor x in effects.get(c.0).unwrap_or([]){\nset.push(x)\n}\n}',
     'for c in f.body.calls{\nfor x in effects.get(c.0).unwrap_or([]){\nif x!="fs"{\nset.push(x)\n}\n}\n}'),
    ('with-discharges-stdio', 'for h in expand([name.name]){\nself.handled.push(h)\n}', 'for h in expand([name.name]){\nself.handled.push(h)\n}\nself.handled.push("stdio")'),
    # 9.280: the effect variables (the places t_var_*)
    ('variable-shadows-effect', 'known_effects().contains(x)or x=="noalloc"or x=="nopanic"', 'known_effects().contains(x)and x!="stdio"and x!="fs"or x=="noalloc"or x=="nopanic"'),
    ('argument-holding-function-ignored', 'some(TFn(_,_,_))=>{}\nsome(t)=>{\nif self.holds_fn(t,0){\nreturn true\n}\n}', 'some(TFn(_,_,_))=>{}\nsome(t)=>{\nif false{\nreturn true\n}\n}'),
    ('receiver-holding-function-ignored', 'if not module{\nmatch self.etypes.get(typeck.key(base.span.lo,base.span.hi)){\nsome(t)=>{\nif self.holds_fn(t,0){', 'if not module{\nmatch self.etypes.get(typeck.key(base.span.lo,base.span.hi)){\nsome(t)=>{\nif false{'),
    ('kept-closure-discharged-by-with', 'match self.etypes.get(typeck.key(e.span.lo,e.span.hi)){\nsome(t)=>{\nif self.holds_fn(t,0){\nreturn true\n}\n}\nnone=>return true\n}', 'match self.etypes.get(typeck.key(e.span.lo,e.span.hi)){\nsome(t)=>{\nif false{\nreturn true\n}\n}\nnone=>return true\n}'),
    ('with-discharges-everything', 'for h in expand([name.name]){\nself.handled.push(h)\n}', 'for h in expand([name.name]){\nself.handled.push(h)\n}\nself.handled.push("fs")\nself.handled.push("time")'),
]


def cmd_mutants(a):
    """Build the checker with one edit at a time (about two minutes each) and run the oracle: a mutant is caught if it makes a violation."""
    import shutil
    work = os.path.abspath(a.work)
    src = os.path.abspath(a.selfhost)
    os.makedirs(work, exist_ok=True)
    first, count = a.seeds
    caught = 0
    names = a.only.split(',') if a.only else [m[0] for m in MUTANTS]
    for name, old, new in MUTANTS:
        if name not in names:
            continue
        dst = os.path.join(work, 'm-' + name)
        shutil.rmtree(dst, ignore_errors=True)
        shutil.copytree(src, dst, ignore=shutil.ignore_patterns('target', '.git'))
        f = os.path.join(dst, 'src', 'effects.sq')
        text = open(f, encoding='utf-8', newline='').read()
        if text.count(old) != 1:
            print('%-28s the edit does not apply (%d places): the source moved' % (name, text.count(old)))
            continue
        open(f, 'w', encoding='utf-8', newline='').write(text.replace(old, new))
        exe = os.path.join(dst, 'siq-mutant.exe' if os.name == 'nt' else 'siq-mutant')
        rc, out, err = run([os.path.abspath(a.seed), 'build', '-o', exe], dst, timeout=1800)
        if rc != 0 or not os.path.exists(exe):
            print('%-28s does not build: %s' % (name, (out + err).strip().splitlines()[:1]))
            continue
        sub = os.path.join(work, 'run-' + name)
        found = []
        with concurrent.futures.ThreadPoolExecutor(a.jobs) as ex:
            for seed, status, detail, text2, result, d in ex.map(one, [(exe, sub, s) for s in range(first, first + count)]):
                if status == 'violation':
                    found.append(seed)
        caught += 1 if found else 0
        print('%-28s %s' % (name, 'caught by seeds %s' % found[:5] if found else 'SURVIVED %d seeds' % count), flush=True)
        shutil.rmtree(dst, ignore_errors=True)
        shutil.rmtree(sub, ignore_errors=True)
    print('caught %d of %d' % (caught, len([m for m in MUTANTS if m[0] in names])))


def main():
    if len(sys.argv) > 1 and sys.argv[1] == 'mutants':
        ap = argparse.ArgumentParser()
        ap.add_argument('cmd')
        ap.add_argument('--seed', required=True, help='the compiler that builds the mutants (the pinned seed)')
        ap.add_argument('--selfhost', default=os.path.join(HERE, '..', '..', '..', 'selfhost'))
        ap.add_argument('--work', required=True)
        ap.add_argument('--seeds', nargs=2, type=int, default=[1, 300])
        ap.add_argument('--jobs', type=int, default=4)
        ap.add_argument('--only', default='')
        return cmd_mutants(ap.parse_args())
    if len(sys.argv) > 1 and sys.argv[1] == 'gen':
        ap = argparse.ArgumentParser()
        ap.add_argument('cmd')
        ap.add_argument('seed', type=int)
        return cmd_gen(ap.parse_args())
    if len(sys.argv) > 1 and sys.argv[1] == 'reduce':
        ap = argparse.ArgumentParser()
        ap.add_argument('cmd')
        ap.add_argument('file')
        ap.add_argument('--siq', default=os.environ.get('SIQ', 'siq'))
        ap.add_argument('--work', default=os.path.join(os.getcwd(), 'effects-reduce'))
        return cmd_reduce(ap.parse_args())
    ap = argparse.ArgumentParser()
    ap.add_argument('--siq', default=os.environ.get('SIQ', 'siq'))
    ap.add_argument('--work', default=os.environ.get('SIQOD_TEST_TMP', os.path.join(os.getcwd(), 'effects-work')))
    ap.add_argument('--seeds', nargs=2, type=int, default=[1, 200])
    ap.add_argument('--jobs', type=int, default=4)
    ap.add_argument('--keep', action='store_true')
    sys.exit(cmd_main(ap.parse_args()))


if __name__ == '__main__':
    main()
