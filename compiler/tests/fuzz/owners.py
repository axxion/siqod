"""Random programs that take values apart and put them together again, run everywhere, with a model in the generator as the oracle.

    python owners.py --siq PATH --work DIR --seeds FIRST COUNT [--jobs N] [--boxed] [--split] [--wasm] [--interp] [--quarantine] [--waits] [--boxes] [--pads] [--keep]
    python owners.py --print SEED

`names.py` looks at one struct under several names; this one looks at what the counts do to values that own other values: a recursive enum whose variants are
taken apart in a `match` and built again (in the same block, on one way only, or not at all), `Opt`s and tuples, lists of lists, of enums, of optionals and of
closures, a map of structs, closures kept in a struct and in a list that hold any of these. Each program has a few functions with borrowed, `mut` and `own` parameters
that change places at any depth (`w.ns[i].xs.push(e)`, `w.p.0.xs`, `w.m[k].s`), move a value out and in again in a loop, leave early (`return`, `?`, `break`,
`continue`) past a `defer`, and call each other with the same value in two arguments.

A program is made from the seed alone, and every piece of it is made together with a Python function that does the same to values that never change, so the lines
expected come from no part of the compiler. Programs that would grow too much, or index out of a list, give way to the next draw. Native code is built with
`--check-leaks`: it must print those lines and end with status 0. With `--quarantine` the build is told to fill freed blocks and never to use them again
(`SIQ_QUARANTINE`), so that a use after free shows where it happens. A finding is the file `DIR/owners-SEED.sq` and a line on standard output.
"""
import argparse
import os
import random
import re
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor

EXE = ".exe" if os.name == "nt" else ""
MOD = 1000003
NODE = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "wasm_node.mjs")

HEAD = """struct N{
a:Int
s:Str
xs:List[Int]
}
enum E{
Nil
A(Int,N)
B(E,List[Int])
C(N)
D{l:E,r:E}
K(Str,E)
}
struct T{
a:Int
s:Str
b:Int
}
struct U{
a:Int
b:Int
}
struct W{
e:E
o:Opt[N]
ns:List[N]
p:(N,List[Int])
m:Map[Int,N]
f:|N|->N
fs:List[|N|->N]
es:List[E]
v:List[List[Int]]
os:List[Opt[N]]
ts:List[T]
us:List[U]
}
fn h_l(l:List[Int])->Int{
var h=l.len()+1
for x in l{
h=(h*31+x)%1000003
}
h
}
fn h_s(s:Str)->Int{
var h=7
for c in s.chars(){
h=(h*33+c.code())%1000003
}
h
}
fn h_n(n:N)->Int{
(n.a*7+h_s(n.s)*3+h_l(n.xs))%1000003
}
fn h_e(e:E)->Int{
match e{
Nil=>3
A(i,n)=>(i*5+h_n(n)+11)%1000003
B(x,l)=>(h_e(x)*17+h_l(l)+13)%1000003
C(n)=>(h_n(n)*19+1)%1000003
D{l,r}=>(h_e(l)*23+h_e(r)*29+17)%1000003
K(s,x)=>(h_s(s)+h_e(x)*37+19)%1000003
}
}
fn h_o(o:Opt[N])->Int{
match o{
some(n)=>h_n(n)+1
none=>5
}
}
fn h_p(p:(N,List[Int]))->Int{
(h_n(p.0)*3+h_l(p.1))%1000003
}
fn h_h(l:List[N])->Int{
var h=l.len()
for x in l{
h=(h*31+h_n(x))%1000003
}
h
}
fn h_g(l:List[E])->Int{
var h=l.len()
for x in l{
h=(h*31+h_e(x))%1000003
}
h
}
fn h_v(l:List[List[Int]])->Int{
var h=l.len()
for x in l{
h=(h*31+h_l(x))%1000003
}
h
}
fn h_q(l:List[Opt[N]])->Int{
var h=l.len()
for x in l{
h=(h*31+h_o(x))%1000003
}
h
}
fn h_m(m:Map[Int,N])->Int{
var h=m.len()
for (k,x) in m.entries(){
h=(h*31+k*7+h_n(x))%1000003
}
h
}
fn h_f(f:|N|->N)->Int{
h_n(f(N{a:1,s:"q",xs:[2]}))
}
fn h_r(l:List[|N|->N])->Int{
var h=l.len()
for f in l{
h=(h*31+h_f(f))%1000003
}
h
}
fn h_t(t:T)->Int{
(t.a*7+h_s(t.s)*3+t.b)%1000003
}
fn h_u(u:U)->Int{
(u.a*31+u.b)%1000003
}
fn h_z(l:List[T])->Int{
var h=l.len()
for x in l{
h=(h*31+h_t(x))%1000003
}
h
}
fn h_y(l:List[U])->Int{
var h=l.len()
for x in l{
h=(h*31+h_u(x))%1000003
}
h
}
fn h_w(w:W)->Int{
(h_e(w.e)+h_o(w.o)*3+h_h(w.ns)*5+h_p(w.p)*7+h_m(w.m)*11+h_f(w.f)*13+h_r(w.fs)*17+h_g(w.es)*19+h_v(w.v)*23+h_q(w.os)*29+h_z(w.ts)*31+h_y(w.us)*37)%1000003
}
fn mk_n(i:Int)->N{
N{a:i,s:"n{i}",xs:[i,i+1]}
}
fn rot(e:E)->E{
match e{
Nil=>E.Nil
A(i,n)=>E.A(i+1,n)
B(x,l)=>E.B(rot(x),l)
C(n)=>E.C(n)
D{l,r}=>E.D{l:r,r:l}
K(s,x)=>E.K(s+"k",rot(x))
}
}
fn grow(own e:E,n:N)->E{
match e{
Nil=>E.C(n)
A(i,m)=>E.B(E.C(m),[i])
B(x,l)=>E.B(grow(own x,n),l+[n.a])
C(m)=>E.A(m.a,n)
D{l,r}=>E.D{l:grow(own l,n),r:r}
K(s,x)=>E.K(n.s,x)
}
}
fn mk_w(i:Int)->W{
let n=mk_n(i)
var m:Map[Int,N]=Map.new()
m.insert(0,n)
m.insert(1,mk_n(i+1))
W{e:E.A(i,n),o:some(n),ns:[n,mk_n(i+2)],p:(n,[i]),m:m,f:|q|N{a:q.a+n.a,s:q.s,xs:n.xs+q.xs},fs:[],es:[E.Nil,E.C(n)],v:[[i],[i+1,i+2]],os:[none,some(n)],ts:[T{a:i,s:n.s,b:2}],us:[U{a:i,b:3},U{a:4,b:i}]}
}
"""

# The rounds as tasks. With an argument they are cancelled after some waits instead (one, two, three... waits), and the last ones are let run.
WAITS = """fn many(g:W,waits:Int){
task.scope(|s|{
var hs=[]
for i in 0..4{
hs.push(s.spawn(||round(i,g)))
}
if waits>=0{
for _k in 0..waits{
task.yield_now()
}
for h in hs{
h.cancel()
}
}else{
round(4,g)
}
})
}
let g=mk_w(7)
if env.args().len()>0{
for k in 0..24{
many(g,k)
}
}else{
many(g,-1)
}
"""

TY = {"I": "Int", "S": "Str", "L": "List[Int]", "N": "N", "E": "E", "O": "Opt[N]", "P": "(N,List[Int])", "H": "List[N]", "G": "List[E]", "V": "List[List[Int]]",
      "Q": "List[Opt[N]]", "M": "Map[Int,N]", "F": "|N|->N", "R": "List[|N|->N]", "W": "W",
      "T": "T", "U": "U", "Z": "List[T]", "Y": "List[U]"}
WF = [("e", "E"), ("o", "O"), ("ns", "H"), ("p", "P"), ("m", "M"), ("f", "F"), ("fs", "R"), ("es", "G"), ("v", "V"), ("os", "Q"), ("ts", "Z"), ("us", "Y")]
NF = [("a", "I"), ("s", "S"), ("xs", "L")]
FIELDS = {"N": NF, "W": WF, "T": [("a", "I"), ("s", "S"), ("b", "I")], "U": [("a", "I"), ("b", "I")], "P": [("0", "N"), ("1", "L")]}
ELEM = {"L": "I", "H": "N", "G": "E", "V": "L", "Q": "O", "R": "F", "Z": "T", "Y": "U"}
VARIANTS = {"Nil": "", "A": "IN", "B": "EL", "C": "N", "D": "EE", "K": "SE"}
HEAP = "SLNEOPHGVQMFRWTUZY"


class Skip(Exception):
    """The program grows too much or would trap."""


class Ret(Exception):
    def __init__(self, v):
        self.v = v


class Brk(Exception):
    pass


class Cont(Exception):
    pass


class Model:
    """The hashes and the helpers of `HEAD`, on values that never change: numbers, texts, tuples; a map is a sorted tuple of pairs, a closure a Python function."""

    def __init__(self, fuel):
        self.fuel = fuel

    def burn(self, n=1):
        self.fuel -= n
        if self.fuel < 0:
            raise Skip()

    def L(self, l):
        self.burn(1 + len(l) // 8)
        h = len(l) + 1
        for x in l:
            h = (h * 31 + x) % MOD
        return h

    def S(self, s):
        self.burn(1 + len(s) // 8)
        h = 7
        for c in s:
            h = (h * 33 + ord(c)) % MOD
        return h

    def I(self, i):
        return i

    def N(self, n):
        return (n[0] * 7 + self.S(n[1]) * 3 + self.L(n[2])) % MOD

    def E(self, e):
        self.burn()
        k = e[0]
        if k == "Nil":
            return 3
        if k == "A":
            return (e[1] * 5 + self.N(e[2]) + 11) % MOD
        if k == "B":
            return (self.E(e[1]) * 17 + self.L(e[2]) + 13) % MOD
        if k == "C":
            return (self.N(e[1]) * 19 + 1) % MOD
        if k == "D":
            return (self.E(e[1]) * 23 + self.E(e[2]) * 29 + 17) % MOD
        return (self.S(e[1]) + self.E(e[2]) * 37 + 19) % MOD

    def O(self, o):
        return 5 if o is None else self.N(o[0]) + 1

    def P(self, p):
        return (self.N(p[0]) * 3 + self.L(p[1])) % MOD

    def many(self, l, f):
        h = len(l)
        for x in l:
            h = (h * 31 + f(x)) % MOD
        return h

    def H(self, l):
        return self.many(l, self.N)

    def G(self, l):
        return self.many(l, self.E)

    def V(self, l):
        return self.many(l, self.L)

    def Q(self, l):
        return self.many(l, self.O)

    def M(self, m):
        return self.many(m, lambda e: e[0] * 7 + self.N(e[1]))

    def F(self, f):
        self.burn()
        return self.N(f((1, "q", (2,))))

    def R(self, l):
        return self.many(l, self.F)

    def T(self, t):
        return (t[0] * 7 + self.S(t[1]) * 3 + t[2]) % MOD

    def U(self, u):
        return (u[0] * 31 + u[1]) % MOD

    def Z(self, l):
        return self.many(l, self.T)

    def Y(self, l):
        return self.many(l, self.U)

    def W(self, w):
        fs = (self.E, self.O, self.H, self.P, self.M, self.F, self.R, self.G, self.V, self.Q, self.Z, self.Y)
        return sum(f(x) * k for f, x, k in zip(fs, w, (1, 3, 5, 7, 11, 13, 17, 19, 23, 29, 31, 37))) % MOD


def mk_n(i):
    return (i, f"n{i}", (i, i + 1))


def mk_w(i):
    n = mk_n(i)
    return (("A", i, n), (n,), (n, mk_n(i + 2)), (n, (i,)), ((0, n), (1, mk_n(i + 1))), lambda q: (q[0] + n[0], q[1], n[2] + q[2]), (), (("Nil",), ("C", n)),
            ((i,), (i + 1, i + 2)), (None, (n,)), ((i, n[1], 2),), ((i, 3), (4, i)))


def rot(e):
    k = e[0]
    if k == "A":
        return ("A", e[1] + 1, e[2])
    if k == "B":
        return ("B", rot(e[1]), e[2])
    if k == "D":
        return ("D", e[2], e[1])
    if k == "K":
        return ("K", e[1] + "k", rot(e[2]))
    return e


def grow(e, n):
    k = e[0]
    if k == "Nil":
        return ("C", n)
    if k == "A":
        return ("B", ("C", e[2]), (e[1],))
    if k == "B":
        return ("B", grow(e[1], n), e[2] + (n[0],))
    if k == "C":
        return ("A", e[1][0], n)
    if k == "D":
        return ("D", grow(e[1], n), e[2])
    return ("K", n[1], e[2])


def swap_at(t, i, v):
    return t[:i] + (v,) + t[i + 1:]


def m_get(m, k):
    for e in m:
        if e[0] == k:
            return e[1]
    raise Skip()


def m_put(m, k, v):
    return tuple(sorted([e for e in m if e[0] != k] + [(k, v)], key=lambda e: e[0]))


class Place:
    """Something a program can read, and change when `mut`: its text, type, root variable, and how the model reads and writes it."""

    def __init__(self, text, ty, root, mut, get, put):
        self.text, self.ty, self.root, self.mut, self.get, self.put = text, ty, root, mut, get, put

    def field(self, i):
        name, ty = FIELDS[self.ty][i]
        return Place(f"{self.text}.{name}", ty, self.root, self.mut, lambda e: self.get(e)[i], lambda e, v: self.put(e, swap_at(self.get(e), i, v)))

    def index(self, name):
        def get(e):
            l, i = self.get(e), e[name]
            if i >= len(l):
                raise Skip()
            return l[i]

        def put(e, v):
            get(e)
            self.put(e, swap_at(self.get(e), e[name], v))
        return Place(f"{self.text}[{name}]", ELEM[self.ty], self.root, self.mut, get, put)

    def key(self, k):
        def put(e, v):
            m_get(self.get(e), k)
            self.put(e, m_put(self.get(e), k, v))
        return Place(f"{self.text}[{k}]", "N", self.root, self.mut, lambda e: m_get(self.get(e), k), put)


def var(name, ty, mut):
    return Place(name, ty, name, mut, lambda e: e[name], lambda e, v: e.__setitem__(name, v))


class Fn:
    def __init__(self, name, params, ret):
        self.name, self.params, self.ret = name, params, ret
        self.lines, self.run = [], None


class Prog:
    def __init__(self, seed, waits=False):
        # With `waits` every function waits here and there, and the rounds are tasks that hold the same value.
        self.waits = waits
        self.r = random.Random(seed)
        self.n = 0
        self.model = Model(60000)
        self.out = []
        self.fns = []

    def name(self, p):
        self.n += 1
        return f"{p}{self.n}"

    def chance(self, p):
        return self.r.random() < p

    # ---------------------------------------------------------------- expressions: (text, function of the environment)
    def places(self, sc, ty, mut=False, deep=3, avoid=()):
        found = []

        def walk(p, d):
            if p.ty == ty:
                found.append(p)
            if d and p.ty in FIELDS:
                for i in range(len(FIELDS[p.ty])):
                    walk(p.field(i), d - 1)
        for p in sc:
            if p.root not in avoid and (p.mut or not mut):
                walk(p, deep)
        return found

    def num(self, sc, d, avoid=()):
        r = self.r
        k = r.randrange(7)
        if k == 0 or d <= 0:
            n = r.randrange(9)
            return str(n), lambda e: n
        if k == 1:
            ps = self.places(sc, "I", avoid=avoid)
            if ps:
                p = r.choice(ps)
                return p.text, p.get
        if k in (2, 3):
            ty = r.choice(HEAP)
            ps = self.places(sc, ty, avoid=avoid)
            if ps:
                p = r.choice(ps)
                h = getattr(self.model, ty)
                return f"h_{ty.lower()}({p.text})", lambda e: h(p.get(e))
        if k == 4:
            ty = r.choice("LHGVQZY")
            ps = self.places(sc, ty, avoid=avoid)
            if ps:
                p = r.choice(ps)
                return f"{p.text}.len()", lambda e: len(p.get(e))
        a, b = self.num(sc, d - 1, avoid), self.num(sc, d - 1, avoid)
        return f"(({a[0]}+{b[0]}*3)%1009)", lambda e: (a[1](e) + b[1](e) * 3) % 1009

    def expr(self, sc, ty, d=2, avoid=()):
        """A value of type `ty` from the names in `sc` (not the variables in `avoid`)."""
        r, m = self.r, self.model
        if ty == "I":
            return self.num(sc, d, avoid)
        ps = self.places(sc, ty, avoid=avoid)
        if ps and (d <= 0 or self.chance(0.45)):
            p = r.choice(ps)
            return p.text, p.get

        def sub(t):
            return self.expr(sc, t, d - 1, avoid)
        if d > 0 and self.chance(0.12):
            c, a, b = self.num(sc, 1, avoid), sub(ty), sub(ty)
            if ty != "F" and (a[0] != "none" or b[0] != "none"):
                return f"(if {c[0]}%2==0\x7b{a[0]}\x7delse\x7b{b[0]}\x7d)", lambda e: a[1](e) if c[1](e) % 2 == 0 else b[1](e)
        if d > 0 and self.chance(0.2):
            fs = [f for f in self.fns if f.ret == ty and all(q[1] != "mut" for q in f.params)]
            if fs:
                got = self.call_args(sc, r.choice(fs), avoid, d - 1)
                if got:
                    return got
        if ty == "S":
            if d <= 0:
                n = r.randrange(9)
                return f'"t{n}"', lambda e: f"t{n}"
            a = sub("S")
            i = self.num(sc, 1, avoid)
            x = self.name("s")
            return (f"txt({a[0]},{i[0]})", lambda e: (a[1](e) + str(i[1](e)))[-12:])
        if ty == "L":
            k = r.randrange(4) if d > 0 else 0
            if k == 0:
                xs = [self.num(sc, 1, avoid) for _ in range(r.randrange(4))]
                if xs or True:
                    xs = xs or [("1", lambda e: 1)]
                    return "[" + ",".join(x[0] for x in xs) + "]", lambda e: tuple(x[1](e) for x in xs)
            a = sub("L")
            if k == 1:
                b = sub("L")
                return f"({a[0]}+{b[0]})", lambda e: a[1](e) + b[1](e)
            if k == 2:
                c = self.num(sc, 1, avoid)
                q = self.name("q")
                return f"{self.paren(a[0])}.map(|{q}|({q}+{c[0]})%1013)", lambda e: tuple((x + c[1](e)) % 1013 for x in a[1](e))
            return f"{self.paren(a[0])}.reversed()", lambda e: a[1](e)[::-1]
        if ty == "N":
            k = r.randrange(6) if d > 0 else 0
            if k == 1:
                a, b, c = self.num(sc, 1, avoid), sub("S"), sub("L")
                return f"N\x7ba:{a[0]},s:{b[0]},xs:{c[0]}\x7d", lambda e: (a[1](e), b[1](e), c[1](e))
            if k == 2:
                o, n = sub("O"), sub("N")
                if o[0] not in ("none",):
                    return f"{self.paren(o[0])}.unwrap_or({n[0]})", lambda e: self.both(o[1](e), n[1](e))
            if k == 3:
                f = self.places(sc, "F", avoid=avoid)
                if f:
                    f, n = r.choice(f), sub("N")

                    def go(e):
                        m.burn()
                        return f.get(e)(n[1](e))
                    return f"({f.text})({n[0]})", go
            if k == 4:
                l, i, n = sub("H"), self.num(sc, 1, avoid), sub("N")

                def at(e):
                    a, b, c = l[1](e), i[1](e), n[1](e)
                    return a[b] if b < len(a) else c
                return f"{self.paren(l[0])}.at({i[0]},{n[0]})", at
            i = self.num(sc, 1, avoid)
            return f"mk_n({i[0]})", lambda e: mk_n(i[1](e))
        if ty == "T":
            a, b, c = self.num(sc, 1, avoid), self.expr(sc, "S", 0, avoid), self.num(sc, 1, avoid)
            return f"T\x7ba:{a[0]},s:{b[0]},b:{c[0]}\x7d", lambda e: (a[1](e), b[1](e), c[1](e))
        if ty == "U":
            a, b = self.num(sc, 1, avoid), self.num(sc, 1, avoid)
            return f"U\x7ba:{a[0]},b:{b[0]}\x7d", lambda e: (a[1](e), b[1](e))
        if ty == "O":
            if d <= 0 or self.chance(0.25):
                return "none", lambda e: None
            if self.chance(0.3):
                l, i = sub("H"), self.num(sc, 1, avoid)

                def got(e):
                    a, b = l[1](e), i[1](e)
                    return (a[b],) if b < len(a) else None
                return f"{self.paren(l[0])}.get({i[0]})", got
            n = sub("N")
            return f"some({n[0]})", lambda e: (n[1](e),)
        if ty == "P":
            n, l = sub("N"), sub("L")
            return f"({n[0]},{l[0]})", lambda e: (n[1](e), l[1](e))
        if ty == "E":
            if d <= 0:
                return "E.Nil", lambda e: ("Nil",)
            k = r.randrange(9)
            if k == 0:
                x = sub("E")
                return f"rot({x[0]})", lambda e: rot(x[1](e))
            if k == 1:
                x = sub("E")
                return self.rebuild(sc, x, d, avoid)
            v = r.choice(list(VARIANTS))
            parts = [sub(t) if t != "I" else self.num(sc, 1, avoid) for t in VARIANTS[v]]
            return self.variant(v, [p[0] for p in parts]), lambda e: (v,) + tuple(p[1](e) for p in parts)
        if ty in ELEM:
            t = ELEM[ty]
            if d > 0 and self.chance(0.25):
                a, b = sub(ty), sub(ty)
                return f"({a[0]}+{b[0]})", lambda e: self.capped(a[1](e) + b[1](e))
            if d > 1 and ty in "HGVZY" and self.chance(0.25):
                return self.mapped(sc, ty, d, avoid)
            xs = [sub(t) for _ in range(r.randrange(1, 4))]
            if ty == "Q" and all(x[0] == "none" for x in xs):
                xs.append(("some(mk_n(3))", lambda e: (mk_n(3),)))
            if ty == "R":
                return self.typed(sc, "R", xs)
            return "[" + ",".join(x[0] for x in xs) + "]", lambda e: tuple(x[1](e) for x in xs)
        if ty == "M":
            a, b = sub("N"), sub("N")
            return f"Map.of([(0,{a[0]}),(1,{b[0]})])", lambda e: ((0, a[1](e)), (1, b[1](e)))
        if ty == "F":
            return self.closure(sc, d, avoid)
        i = self.num(sc, 1, avoid)
        return f"mk_w({i[0]})", lambda e: mk_w(i[1](e))

    def typed(self, sc, ty, xs):
        return "[" + ",".join(x[0] for x in xs) + "]", lambda e: tuple(x[1](e) for x in xs)

    def paren(self, t):
        return t if t[-1] in ")]" and t[0] in "([" or t.replace(".", "").replace("_", "").isalnum() else f"({t})"

    def both(self, o, n):
        return n if o is None else o[0]

    def capped(self, l):
        if len(l) > 400:
            raise Skip()
        return l

    def variant(self, v, parts):
        if v == "Nil":
            return "E.Nil"
        if v == "D":
            return f"E.D\x7bl:{parts[0]},r:{parts[1]}\x7d"
        return f"E.{v}({','.join(parts)})"

    def pattern(self, v, names):
        if v == "Nil":
            return "Nil"
        if v == "D":
            return f"D\x7bl:{names[0]},r:{names[1]}\x7d"
        return f"{v}({','.join(names)})"

    def arms(self, make):
        """A `match` over `E`: `make(variant, names of its payloads, their places)` gives an arm (text, function)."""
        vs = list(VARIANTS)
        self.r.shuffle(vs)
        rest = self.r.randrange(2, 6)
        text, table = [], {}
        for v in vs[:rest]:
            names = [self.name("u") for _ in VARIANTS[v]]
            body = make(v, names, [var(n, t, False) for n, t in zip(names, VARIANTS[v])])
            text.append(f"{self.pattern(v, names)}=>{body[0]}")
            table[v] = (names, body[1])
        body = make(None, [], [])
        text.append(f"_=>{body[0]}")

        def go(x, e):
            names, f = table.get(x[0], ([], body[1]))
            for n, y in zip(names, x[1:]):
                e[n] = y
            return f(e)
        return "\x7b\n" + "\n".join(text) + "\n\x7d", go

    def rebuild(self, sc, x, d, avoid):
        def make(v, names, ps):
            y = self.expr(sc + ps * 2, "E", 1, avoid)
            if v and self.chance(0.6):
                # The same number of payloads as the variant taken apart: the cell can be used again.
                w = self.r.choice([k for k in VARIANTS if len(VARIANTS[k]) == len(VARIANTS[v])])
                parts = [self.expr(ps if any(q.ty == t for q in ps) and self.chance(0.7) else sc + ps, t, 1, avoid) for t in VARIANTS[w]]
                return self.variant(w, [p[0] for p in parts]), lambda e: (w,) + tuple(p[1](e) for p in parts)
            return y
        arms = self.arms(make)
        return f"(match {self.paren(x[0])}{arms[0]})", lambda e: arms[1](x[1](e), e)

    def mapped(self, sc, ty, d, avoid):
        t = ELEM[ty]
        l = self.expr(sc, ty, d - 1, avoid)
        q = self.name("q")
        b = self.expr(sc + [var(q, t, False)] * 3, t, 1, avoid)

        def go(e):
            out = []
            for x in l[1](e):
                self.model.burn()
                e[q] = x
                out.append(b[1](e))
            return tuple(out)
        return f"{self.paren(l[0])}.map(|{q}|{b[0]})", go

    def closure(self, sc, d, avoid):
        """A closure that is kept: it holds copies of what it names."""
        q = self.name("q")
        r = self.r
        ps = [p for t in "NLEHPOFTZY" for p in self.places(sc, t, avoid=avoid)]
        r.shuffle(ps)
        seen = ps[:2]
        lines, steps = [], []
        t = self.name("t")
        for p in seen:
            if p.ty == "N":
                lines.append(f"{t}.xs+={p.text}.xs")
                steps.append(lambda e, p=p: e.__setitem__(t, (e[t][0], e[t][1], self.capped(e[t][2] + p.get(e)[2]))))
            elif p.ty == "L":
                lines.append(f"{t}.xs={p.text}")
                steps.append(lambda e, p=p: e.__setitem__(t, (e[t][0], e[t][1], p.get(e))))
            elif p.ty == "F":
                lines.append(f"{t}=({p.text})({t})")
                steps.append(lambda e, p=p: (self.model.burn(3), e.__setitem__(t, p.get(e)(e[t]))))
            else:
                h = getattr(self.model, p.ty)
                lines.append(f"{t}.a=h_{p.ty.lower()}({p.text})")
                steps.append(lambda e, p=p, h=h: e.__setitem__(t, (h(p.get(e)), e[t][1], e[t][2])))
        text = f"|{q}|\x7b\nvar {t}={q}\n" + "".join(x + "\n" for x in lines) + f"{t}\n\x7d"

        def make(e):
            held = dict(e)

            def f(x):
                self.model.burn()
                inner = dict(held)
                inner[q] = inner[t] = x
                for s in steps:
                    s(inner)
                return inner[t]
            return f
        return text, make

    # ---------------------------------------------------------------- statements: they add lines and give a function (environment, defers)
    def call_args(self, sc, f, avoid, d, places=()):
        """A call of `f`: (text, function) or none. `places` are what its `mut` parameters get."""
        places = list(places)
        roots = tuple(p.root for p in places) + tuple(avoid)
        text, evs, outs = [], [], []
        for n, mode, t in f.params:
            if mode == "mut":
                p = places.pop(0)
                text.append(f"mut {p.text}")
                evs.append(p.get)
                outs.append((n, p))
            elif mode == "own":
                # (an expression in parentheses is a temporary: `own` of a variable would end it)
                x = self.expr(sc, t, max(d, 0), roots)
                if any(x[0] == p.text for p in sc):
                    x = self.expr([], t, 1) if t != "W" else ("mk_w(4)", lambda e: mk_w(4))
                text.append(f"own {x[0]}")
                evs.append(x[1])
            else:
                x = self.expr(sc, t, max(d, 0), roots)
                text.append(x[0])
                evs.append(x[1])

        # A field handed over with `own` is of a variable that no other argument names (`E0452`).
        for i, (_, mode, _) in enumerate(f.params):
            root = re.match(r"own (\w+)[.\[]", text[i])
            if root and any(re.search(rf"\b{root[1]}\b", x) for j, x in enumerate(text) if j != i):
                return None

        def go(e):
            self.model.burn(3)
            # What is lent for change is read last.
            vals = [None if mode == "mut" else ev(e) for (_, mode, _), ev in zip(f.params, evs)]
            inner = {n: (ev(e) if mode == "mut" else v) for (n, mode, _), ev, v in zip(f.params, evs, vals)}
            try:
                res = f.run(inner)
            except Ret as x:
                res = x.v
            for n, p in outs:
                p.put(e, inner[n])
            return res
        return f"{f.name}({','.join(text)})", go

    def block(self, sc, depth, loop, ret, lines, size=None):
        """Statements in a scope of their own."""
        sc = list(sc)
        steps = []
        for _ in range(size or self.r.randrange(1, 4)):
            if self.waits and self.chance(0.3):
                lines.append("task.yield_now()")
            s = self.stmt(sc, depth, loop, ret, lines)
            if s:
                steps.append(s)
        if not steps:
            lines.append("let _z=0")

        def go(e, last=None):
            defers = []
            try:
                for s in steps:
                    self.model.burn()
                    s(e, defers)
                if last:
                    # The value of the block is worked out before its `defer`s run.
                    last(e)
            except Skip:
                raise
            except (Ret, Brk, Cont):
                for f in reversed(defers):
                    f(e)
                raise
            for f in reversed(defers):
                f(e)
        return go

    def stmt(self, sc, depth, loop, ret, lines):
        r = self.r
        for _ in range(8):
            k = r.choice(["let", "let", "set", "set", "set", "push", "push", "push", "list", "list", "index", "index", "index", "key", "match", "match", "match", "opt", "opt", "if",
                          "for", "each", "call", "call", "call", "print", "exit", "defer", "swap", "turn", "turn", "acc", "try", "while"])
            s = getattr(self, "s_" + k)(sc, depth, loop, ret, lines)
            if s:
                return s
        return self.s_print(sc, depth, loop, ret, lines)

    def s_let(self, sc, depth, loop, ret, lines):
        ty = self.r.choice("LNNEEOPHGVQFRSWTUZY")
        x = self.expr(sc, ty, 2)
        n = self.name("v")
        mut = self.chance(0.7)
        lines.append(f"{'var' if mut else 'let'} {n}:{TY[ty]}={x[0]}")
        sc.append(var(n, ty, mut))
        return lambda e, d: e.__setitem__(n, x[1](e))

    def s_set(self, sc, depth, loop, ret, lines):
        ty = self.r.choice("LLNNEEEOPHGVQFRSMTUZZYY")
        ps = self.places(sc, ty, True)
        if not ps:
            return None
        p = self.r.choice(ps)
        near = [q for q in sc if q.root == p.root]
        x = self.expr(near * 3 + sc, ty, 2)
        if x[0] == p.text:
            return None
        lines.append(f"{p.text}={x[0]}")
        return lambda e, d: p.put(e, x[1](e))

    def s_push(self, sc, depth, loop, ret, lines):
        ps = [p for t in "LHGVQRZY" for p in self.places(sc, t, True)]
        if not ps:
            return None
        p = self.r.choice(ps)
        x = self.expr(sc, ELEM[p.ty], 1)
        if self.chance(0.75):
            lines.append(f"{p.text}.push({x[0]})")
            return lambda e, d: self.push(p, e, x[1](e), None)
        i = self.r.randrange(2)
        lines.append(f"if {p.text}.len()>={i}\x7b\n{p.text}.insert({i},{x[0]})\n\x7d")
        return lambda e, d: self.push(p, e, x[1](e), i) if len(p.get(e)) >= i else None

    def push(self, p, e, v, i):
        l = p.get(e)
        self.capped(l)
        p.put(e, l + (v,) if i is None else l[:i] + (v,) + l[i:])

    def s_list(self, sc, depth, loop, ret, lines):
        ps = [p for t in "LHGVQRZY" for p in self.places(sc, t, True)]
        if not ps:
            return None
        p = self.r.choice(ps)
        k = self.r.choice(["pop", "pop", "remove", "truncate", "reverse", "extend", "clear", "swap"])
        t = p.text
        if k == "pop":
            n = self.name("o")
            h = getattr(self.model, ELEM[p.ty])
            y = self.name("y")
            back = self.chance(0.5)
            use = f"{t}.insert(0,{y})" if back else (f"print(\"p\x7bh_{ELEM[p.ty].lower()}({y})\x7d\")" if ELEM[p.ty] != "I" else f"print(\"p\x7b{y}\x7d\")")
            lines.append(f"let {n}={t}.pop()\nmatch {n}\x7b\nsome({y})=>{use}\nnone=>print(\"e\")\n\x7d")

            def go(e, d):
                l = p.get(e)
                if not l:
                    self.out.append("e")
                    return
                p.put(e, l[:-1])
                if back:
                    p.put(e, (l[-1],) + l[:-1])
                else:
                    self.out.append(f"p{h(l[-1])}")
            return go
        if k == "remove":
            n = self.name("v")
            lines.append(f"if {t}.len()>1\x7b\nlet {n}={t}.remove(1)\n{t}.push({n})\n\x7d")
            return lambda e, d: p.put(e, p.get(e)[:1] + p.get(e)[2:] + (p.get(e)[1],)) if len(p.get(e)) > 1 else None
        if k == "truncate":
            lines.append(f"{t}.truncate(2)")
            return lambda e, d: p.put(e, p.get(e)[:2])
        if k == "reverse":
            lines.append(f"{t}.reverse()")
            return lambda e, d: p.put(e, p.get(e)[::-1])
        if k == "extend":
            x = self.expr(sc, p.ty, 1, avoid=(p.root,))
            lines.append(f"{t}.extend({x[0]})" if self.chance(0.5) else f"{t}+={x[0]}")
            return lambda e, d: p.put(e, self.capped(p.get(e) + x[1](e)))
        if k == "swap":
            x = self.expr(sc, ELEM[p.ty], 1, avoid=(p.root,))
            lines.append(f"if {t}.len()>1\x7b\n({t}[0],{t}[1])=({t}[1],{t}[0])\n\x7d")
            return lambda e, d: p.put(e, (p.get(e)[1], p.get(e)[0]) + p.get(e)[2:]) if len(p.get(e)) > 1 else None
        lines.append(f"{t}.clear()")
        return lambda e, d: p.put(e, ())

    def s_index(self, sc, depth, loop, ret, lines):
        ps = [p for t in "HGVQRLZYZY" for p in self.places(sc, t, self.chance(0.85))]
        if not ps:
            return None
        p = self.r.choice(ps)
        c = self.num(sc, 1)
        i = self.name("i")
        lines.append(f"if not {p.text}.is_empty()\x7b\nlet {i}={c[0]}%{p.text}.len()")
        inner = self.block(sc + [p.index(i)] * 4, depth - 1, loop, ret, lines)
        lines.append("\x7d")

        def go(e, d):
            if p.get(e):
                e[i] = c[1](e) % len(p.get(e))
                inner(e)
        return go

    def s_key(self, sc, depth, loop, ret, lines):
        ps = self.places(sc, "M", True)
        if not ps:
            return None
        p = self.r.choice(ps)
        k = self.r.randrange(4)
        w = self.r.randrange(4)
        if w == 0:
            x = self.expr(sc, "N", 1)
            lines.append(f"{p.text}[{k}]={x[0]}")
            return lambda e, d: p.put(e, m_put(p.get(e), k, x[1](e)))
        if w == 1:
            o = self.places(sc, "O", True)
            if o:
                o = self.r.choice(o)
                lines.append(f"{o.text}={p.text}.remove({k})")

                def take(e, d):
                    got = [x[1] for x in p.get(e) if x[0] == k]
                    p.put(e, tuple(x for x in p.get(e) if x[0] != k))
                    o.put(e, (got[0],) if got else None)
                return take
        if w == 2:
            x = self.num(sc, 1, avoid=(p.root,))
            q = self.name("q")
            lines.append(f"{p.text}.edit({k},mk_n(5),|mut {q}|{q}.xs.push({x[0]}))")

            def edit(e, d):
                old = [v[1] for v in p.get(e) if v[0] == k]
                n = old[0] if old else mk_n(5)
                p.put(e, m_put(p.get(e), k, (n[0], n[1], n[2] + (x[1](e),))))
            return edit
        lines.append(f"if {p.text}.contains({k})\x7b")
        inner = self.block(sc + [p.key(k)] * 4, depth - 1, loop, ret, lines)
        lines.append("\x7d")
        return lambda e, d: inner(e) if any(x[0] == k for x in p.get(e)) else None

    def s_match(self, sc, depth, loop, ret, lines):
        ps = self.places(sc, "E", self.chance(0.7))
        if not ps or depth <= 0:
            return None
        p = self.r.choice(ps)

        def make(v, names, bound):
            inner = []
            steps = []
            if v and p.mut and self.chance(0.6):
                w = self.r.choice([k for k in VARIANTS if len(VARIANTS[k]) == len(VARIANTS[v])] if self.chance(0.7) else list(VARIANTS))
                parts = [self.expr(bound if any(q.ty == t for q in bound) and self.chance(0.7) else sc + bound, t, 1) for t in VARIANTS[w]]
                inner.append(f"{p.text}={self.variant(w, [x[0] for x in parts])}")
                steps.append(lambda e: p.put(e, (w,) + tuple(x[1](e) for x in parts)))
            more = self.block(sc + bound * 2, depth - 1, loop, ret, inner, 1 if steps else None)

            def go(e, last=None):
                for s in steps:
                    s(e)
                more(e, last)
            if self.chance(0.5):
                return "\x7b\n" + "\n".join(inner) + "\n\x7d", go
            # The change after the rest: what was taken apart is used in between.
            late = []
            tail = self.block(sc + bound * 2, 0, loop, ret, late, 1)
            return "\x7b\n" + "\n".join(inner + late) + "\n\x7d", lambda e: go(e, tail)
        arms = self.arms(make)
        lines.append(f"match {p.text}{arms[0]}")
        return lambda e, d: arms[1](p.get(e), e)

    def s_opt(self, sc, depth, loop, ret, lines):
        ps = self.places(sc, "O", True)
        if not ps or depth <= 0:
            return None
        p = self.r.choice(ps)
        q = self.name("q")
        w = self.r.randrange(4)
        if w == 0:
            hs = self.places(sc, "H", True)
            if hs:
                h = self.r.choice(hs)
                lines.append(f"match {p.text}\x7b\nsome({q})=>\x7b\n{p.text}=none\n{h.text}.push({q})\n\x7d\nnone=>{p.text}={h.text}.pop()\n\x7d")

                def go(e, d):
                    o = p.get(e)
                    if o is not None:
                        p.put(e, None)
                        self.push(h, e, o[0], None)
                    else:
                        l = h.get(e)
                        if l:
                            h.put(e, l[:-1])
                            p.put(e, (l[-1],))
                        else:
                            p.put(e, None)
                return go
        if w == 1:
            x = self.num(sc + [var(q, "N", False)] * 3, 1)
            t = self.name("t")
            lines.append(f"match {p.text}\x7b\nsome({q})=>\x7b\nvar {t}={q}\n{t}.xs.push({x[0]})\n{p.text}=some({t})\n\x7d\nnone=>\x7b\x7d\n\x7d")

            def bump(e, d):
                o = p.get(e)
                if o is not None:
                    e[q] = o[0]
                    v = x[1](e)
                    p.put(e, ((o[0][0], o[0][1], o[0][2] + (v,)),))
            return bump
        body, other = [], []
        a = self.block(sc + [var(q, "N", False)] * 3, depth - 1, loop, ret, body)
        b = self.block(sc, depth - 1, loop, ret, other, 1)
        nl = "\n"
        lines.append(f"match {p.text}\x7b\nsome({q})=>\x7b\n{nl.join(body)}\n\x7d\nnone=>\x7b\n{nl.join(other)}\n\x7d\n\x7d")

        def both(e, d):
            o = p.get(e)
            if o is None:
                b(e)
            else:
                e[q] = o[0]
                a(e)
        return both

    def s_if(self, sc, depth, loop, ret, lines):
        if depth <= 0:
            return None
        c = self.num(sc, 2)
        lines.append(f"if {c[0]}%2==0\x7b")
        a = self.block(sc, depth - 1, loop, ret, lines)
        b = None
        if self.chance(0.6):
            lines.append("\x7delse\x7b")
            b = self.block(sc, depth - 1, loop, ret, lines)
        lines.append("\x7d")

        def go(e, d):
            if c[1](e) % 2 == 0:
                a(e)
            elif b:
                b(e)
        return go

    def turns(self, body, e):
        try:
            body(e)
        except Cont:
            pass

    def s_for(self, sc, depth, loop, ret, lines):
        if depth <= 0:
            return None
        n, i = self.r.randrange(2, 5), self.name("i")
        lines.append(f"for {i} in 0..{n}\x7b")
        body = self.block(sc + [var(i, "I", False)], depth - 1, True, ret, lines)
        lines.append("\x7d")

        def go(e, d):
            try:
                for k in range(n):
                    e[i] = k
                    self.turns(body, e)
            except Brk:
                pass
        return go

    def s_while(self, sc, depth, loop, ret, lines):
        """A list used as a stack: the loop ends when it is empty (or after some turns)."""
        ps = [p for t in "HGVLZY" for p in self.places(sc, t, True)]
        if not ps or depth <= 0:
            return None
        p = self.r.choice(ps)
        i, y = self.name("i"), self.name("y")
        lines.append(f"var {i}=0\nwhile {i}<4\x7b\n{i}+=1\nlet {y}=match {p.text}.pop()\x7b\nsome(z)=>z\nnone=>break\n\x7d")
        body = self.block(sc + [var(y, ELEM[p.ty], False)] * 3, depth - 1, True, ret, lines)
        lines.append("\x7d")

        def go(e, d):
            try:
                for _ in range(4):
                    l = p.get(e)
                    if not l:
                        break
                    p.put(e, l[:-1])
                    e[y] = l[-1]
                    self.turns(body, e)
            except Brk:
                pass
        return go

    def s_each(self, sc, depth, loop, ret, lines):
        ps = [p for t in "HGVQRZY" for p in self.places(sc, t)]
        if not ps or depth <= 0:
            return None
        p = self.r.choice(ps)
        x = self.name("x")
        lines.append(f"for {x} in {p.text}\x7b")
        body = self.block(sc + [var(x, ELEM[p.ty], False)] * 3, depth - 1, True, ret, lines)
        lines.append("\x7d")

        def go(e, d):
            try:
                for y in p.get(e):
                    e[x] = y
                    self.turns(body, e)
            except Brk:
                pass
        return go

    def s_acc(self, sc, depth, loop, ret, lines):
        """A closure that is only called, and changes a variable outside it."""
        ls = [p for p in sc if p.ty in "HGVQLZY" and p.mut and p.text == p.root]
        if not ls:
            return None
        a = self.r.choice(ls)
        src = [p for p in self.places(sc, a.ty, avoid=(a.root,))]
        if not src:
            return None
        p, q = self.r.choice(src), self.name("q")
        x = self.expr([s for s in sc if s.root != a.root] + [var(q, ELEM[a.ty], False)] * 4, ELEM[a.ty], 1)
        lines.append(f"{p.text}.for_each(|{q}|\x7b\n{a.text}.push({x[0]})\n\x7d)")

        def go(e, d):
            for y in p.get(e):
                e[q] = y
                self.push(a, e, x[1](e), None)
        return go

    def s_call(self, sc, depth, loop, ret, lines):
        fs = [f for f in self.fns if any(m == "mut" for _, m, _ in f.params)]
        if not fs:
            return None
        f = self.r.choice(fs)
        places, roots = [], []
        for _, m, t in f.params:
            if m == "mut":
                ps = self.places(sc, t, True, avoid=roots)
                if not ps:
                    return None
                p = self.r.choice(ps)
                places.append(p)
                roots.append(p.root)
        c = self.call_args(sc, f, (), 1, places)
        if not c:
            return None
        if f.ret in ELEM or f.ret in "NEOPT":
            n = self.name("v")
            lines.append(f"let {n}={c[0]}")
            sc.append(var(n, f.ret, False))
            return lambda e, d: e.__setitem__(n, c[1](e))
        lines.append(c[0])
        return lambda e, d: c[1](e)

    def s_print(self, sc, depth, loop, ret, lines):
        ps = [p for p in sc if p.ty != "I"]
        if not ps:
            return None
        p = self.r.choice(ps)
        h = getattr(self.model, p.ty)
        lines.append(f'print("\x7bh_{p.ty.lower()}({p.text})\x7d")')
        return lambda e, d: self.out.append(str(h(p.get(e))))

    def s_exit(self, sc, depth, loop, ret, lines):
        c = self.num(sc, 1)
        k = self.r.randrange(3)
        if loop and k:
            lines.append(f"if {c[0]}%3==1\x7b\n{'break' if k == 1 else 'continue'}\n\x7d")

            def leave(e, d):
                if c[1](e) % 3 == 1:
                    raise Brk() if k == 1 else Cont()
            return leave
        if ret is None:
            return None
        x = self.expr(sc, ret, 1)
        lines.append(f"if {c[0]}%5==1\x7b\nreturn {x[0]}\n\x7d")

        def go(e, d):
            if c[1](e) % 5 == 1:
                raise Ret(x[1](e))
        return go

    def s_try(self, sc, depth, loop, ret, lines):
        if ret != "O":
            return None
        x = self.expr(sc, "O", 2)
        if x[0] == "none":
            return None
        n = self.name("v")
        lines.append(f"let {n}={self.paren(x[0])}?")
        sc.append(var(n, "N", False))

        def go(e, d):
            o = x[1](e)
            if o is None:
                raise Ret(None)
            e[n] = o[0]
        return go

    def s_defer(self, sc, depth, loop, ret, lines):
        ps = [p for t in "HGLZY" for p in self.places(sc, t, True)]
        if not ps:
            return None
        p = self.r.choice(ps)
        if self.chance(0.5):
            h = getattr(self.model, p.ty)
            lines.append(f'defer print("d\x7bh_{p.ty.lower()}({p.text})\x7d")')
            return lambda e, d: d.append(lambda e: self.out.append(f"d{h(p.get(e))}"))
        x = self.expr(sc, ELEM[p.ty], 1)
        lines.append(f"defer {p.text}.push({x[0]})")
        return lambda e, d: d.append(lambda e: self.push(p, e, x[1](e), None))

    def s_swap(self, sc, depth, loop, ret, lines):
        ty = self.r.choice("LNEOHGVQFTUZY")
        ps = self.places(sc, ty, True)
        if len(ps) < 2:
            return None
        a, b = self.r.sample(ps, 2)
        if a.text.startswith(b.text) or b.text.startswith(a.text):
            return None
        if self.chance(0.5):
            lines.append(f"({a.text},{b.text})=({b.text},{a.text})")
        else:
            t = self.name("t")
            lines.append(f"let {t}={a.text}\n{a.text}={b.text}\n{b.text}={t}")

        def go(e, d):
            x, y = a.get(e), b.get(e)
            a.put(e, y)
            b.put(e, x)
        return go

    def s_turn(self, sc, depth, loop, ret, lines):
        """A value taken out of its place, changed, and put back, in a loop."""
        ty = self.r.choice("LNEHGVZY")
        ps = self.places(sc, ty, True)
        if not ps:
            return None
        p = self.r.choice(ps)
        t, i = self.name("t"), self.name("i")
        n = self.r.randrange(1, 4)
        inner = []
        tv = var(t, ty, True)
        body = self.block(sc + [tv] * 3, 0, False, None, inner)
        nl = "\n"
        lines.append(f"for {i} in 0..{n}\x7b\nvar {t}={p.text}\n{nl.join(inner)}\n{p.text}={t}\n\x7d")

        def go(e, d):
            for _ in range(n):
                e[t] = p.get(e)
                body(e, lambda e: p.put(e, e[t]))
        return go

    # ---------------------------------------------------------------- functions
    def function(self):
        r = self.r
        params = []
        for _ in range(r.randrange(1, 4)):
            params.append((self.name("p"), r.choice(["", "mut", "mut", "own"]), r.choice("NNLEEOPHGVQWWFTUZY")))
        f = Fn(self.name("f"), params, r.choice("NEOOLHIZT"))
        sc = [var(n, t, m == "mut") for n, m, t in params]
        for n, m, t in params:
            if m == "own":
                sc = [p for p in sc if p.root != n]
                k = self.name("k")
                f.lines.append(f"var {k}={n}")
                sc.append(var(k, t, True))
        firsts = [(l.split()[1].split("=")[0], l.split("=")[1]) for l in f.lines]
        go = self.block(sc, 3, False, f.ret, f.lines, r.randrange(3, 7))
        x = self.expr(sc, f.ret, 2)
        f.lines.append(x[0])

        def run(e):
            for k, n in firsts:
                e[k] = e[n]
            box = []
            go(e, lambda e: box.append(x[1](e)))
            return box[0]
        f.run = run
        self.fns.append(f)

    def text(self):
        for _ in range(self.r.randrange(3, 6)):
            self.function()
        s = HEAD + 'fn txt(s:Str,i:Int)->Str{\nlet t="{s}{i}"\nlet n=t.len()\nif n>12{\nt[n-12..n]\n}else{\nt\n}\n}\n'
        for f in self.fns:
            ps = ",".join(f"{m + ' ' if m else ''}{n}:{TY[t]}" for n, m, t in f.params)
            body = "\n".join(f.lines[:-1])
            s += f"fn {f.name}({ps})->{TY[f.ret]}\x7b\n{body}\n{f.lines[-1]}\n\x7d\n"
        self.main = []
        sc = [var("w", "W", True), var("w2", "W", True), var("n", "N", True), var("e", "E", True)]
        go = self.block(sc, 2, False, None, self.main, 8)
        end = 'print("{h_w(w)} {h_w(w2)} {h_n(n)} {h_e(e)}")'
        first = "if i%2==0\x7bg\x7delse\x7bmk_w(i)\x7d" if self.waits else "mk_w(i)"
        s += f"fn round(i:Int{',g:W)' if self.waits else ')'}\x7b\nvar w={first}\nvar w2=w\nvar n=w.ns[0]\nvar e=E.D\x7bl:w.e,r:w.e\x7d\n"
        s += "\n".join(self.main) + f"\n{end}\n\x7d\n"
        s += WAITS if self.waits else "for i in 0..3\x7b\nround(i)\n\x7d\n"
        self.go = go
        return s

    def expected(self):
        m = self.model
        shared = mk_w(7)
        for i in range(5 if self.waits else 3):
            w = shared if self.waits and i % 2 == 0 else mk_w(i)
            e = {"i": i, "w": w, "w2": w, "n": w[2][0], "e": ("D", w[0], w[0])}
            self.go(e, lambda e: self.out.append(f"{m.W(e['w'])} {m.W(e['w2'])} {m.N(e['n'])} {m.E(e['e'])}"))
        return "\n".join(self.out) + "\n"


def program(seed, waits=False):
    """The text of the program of `seed` and what it prints; one that would grow too much or trap gives way to the next draw."""
    for k in range(400):
        p = Prog(seed * 1000 + k, waits)
        try:
            return p.text(), p.expected()
        except (Skip, RecursionError):
            continue
    raise RuntimeError(f"seed {seed}: no program")


BOXES = """use std.deque
use std.heap
struct N{
a:Int
s:Str
xs:List[Int]
}
struct B{
d:deque.Deque[N]
h:heap.Heap[(Int,Str)]
m:Map[Str,List[N]]
o:OrdMap[Int,N]
x:Set[Str]
a:Array[N,3]
b:Buf[U8]
c:Bytes
t:Str
l:List[N]
}
fn h_s(s:Str)->Int{
var h=7
for c in s.chars(){
h=(h*33+c.code())%1000003
}
h
}
fn h_n(n:N)->Int{
var h=n.xs.len()+1
for x in n.xs{
h=(h*31+x)%1000003
}
(n.a*7+h_s(n.s)*3+h)%1000003
}
fn h_l(l:List[N])->Int{
var h=l.len()
for x in l{
h=(h*31+h_n(x))%1000003
}
h
}
fn h_b(b:B)->Str{
var m=b.m.len()
for (k,v) in b.m.entries(){
m=(m*31+h_s(k)+h_l(v))%1000003
}
var o=b.o.len()
for (k,v) in b.o.entries(){
o=(o*31+k+h_n(v))%1000003
}
var h=b.h
var q=h.len()
loop{
match h.pop(){
some(e)=>q=(q*31+e.0*5+h_s(e.1))%1000003
none=>break
}
}
var x=0
for e in b.x.to_list(){
x=(x*31+h_s(e))%1000003
}
var y=0
for i in 0..b.b.len(){
y=(y*7+b.b[i].to[Int]())%1000003
}
var z=b.c.len()
for i in 0..b.c.len(){
z=(z*7+b.c[i])%1000003
}
"{h_l(b.d.to_list())} {q} {m} {o} {x} {h_l(b.a.to_list())} {y} {z} {h_s(b.t)} {h_l(b.l)}"
}
fn mk(i:Int)->N{
N{a:i,s:"n{i}",xs:[i,i+1]}
}
fn change(mut n:N,i:Int){
n.xs.push(i)
n.s+="c"
}
fn with_mut(mut n:N,f:|mut N|->Int)->Int{
let r=f(mut n)
r+f(mut n)
}
fn with_own(own n:N,f:|own N|->N)->N{
f(own n)
}
fn fresh()->B{
B{d:deque.Deque.from_list([mk(1),mk(2)]),h:heap.Heap.new(),m:Map.of([("a",[mk(3)])]),o:OrdMap.new(),x:Set.new(),a:[mk(4),mk(5),mk(6)],b:Buf.new(4),c:Bytes.of([1,2]),t:"t",l:[mk(7)]}
}
"""


def boxes(seed):
    """A program over the containers of the library, all fields of one struct that is copied and gone back to all the time, and what it prints. The model keeps each
    as a tuple: the heap sorted, the map and the set in key order."""
    r = random.Random(seed)
    m = Model(10**9)

    def h_n(n):
        return m.N(n)

    def h_l(l):
        return m.many(l, m.N)

    def h_b(b):
        def fold(h, items, k=31):
            for x in items:
                h = (h * k + x) % MOD
            return h
        return " ".join(map(str, (
            h_l(b["d"]), fold(len(b["h"]), [e[0] * 5 + m.S(e[1]) for e in sorted(b["h"], reverse=True)]), fold(len(b["m"]), [m.S(k) + h_l(v) for k, v in b["m"]]),
            fold(len(b["o"]), [k + h_n(v) for k, v in b["o"]]), fold(0, [m.S(x) for x in b["x"]]), h_l(b["a"]), fold(0, b["b"], 7), fold(len(b["c"]), b["c"], 7), m.S(b["t"]),
            h_l(b["l"]))))

    def el():
        """An element: made here, or one that others hold."""
        k = r.randrange(6)
        n = r.randrange(9)
        if k == 0:
            return f"mk(i+{n})", lambda b, p, i: mk_n(i + n)
        if k == 1:
            return f"b.a[{n % 3}]", lambda b, p, i: b["a"][n % 3]
        if k == 2:
            return "b.l.first().unwrap_or(p[0])", lambda b, p, i: b["l"][0] if b["l"] else p[0]
        if k == 3:
            return "b.d.front().unwrap_or(p[1])", lambda b, p, i: b["d"][0] if b["d"] else p[1]
        return f"p[(i+{n})%4]", lambda b, p, i: p[(i + n) % 4]

    def grown(n, i):
        return (n[0], n[1] + "c", n[2] + (i,))

    def assoc(t, k, v, ordered):
        out = [e for e in t if e[0] != k]
        if ordered:
            return tuple(sorted(out + [(k, v)], key=lambda e: e[0]))
        return tuple((k, v) if e[0] == k else e for e in t) if len(out) < len(t) else t + ((k, v),)

    def look(t, k):
        return next((e[1] for e in t if e[0] == k), None)

    def op():
        x, f = el()
        n = r.randrange(4)
        key = r.choice("abcd")
        k = r.randrange(34)

        def put(name, g):
            return lambda b, p, i, out: b.__setitem__(name, g(b, p, i))
        if k < 2:
            side = ("back", "front")[k]
            return f"b.d.push_{side}({x})", put("d", lambda b, p, i: b["d"] + (f(b, p, i),) if k == 0 else (f(b, p, i),) + b["d"])
        if k in (2, 3):
            side = ("back", "front")[k - 2]

            def pop(b, p, i, out):
                if b["d"]:
                    e = b["d"][-1] if k == 2 else b["d"][0]
                    b["d"] = b["d"][:-1] if k == 2 else b["d"][1:]
                    b["l"] = b["l"] + (e,)
            return f"match b.d.pop_{side}()\x7b\nsome(e)=>b.l.push(e)\nnone=>\x7b\x7d\n\x7d", pop
        if k == 4:
            return f"let _s=b.d.set({n},{x})", put("d", lambda b, p, i: swap_at(b["d"], n, f(b, p, i)) if n < len(b["d"]) else b["d"])
        if k == 5:
            return f"let _s=b.d.insert({n},{x})", put("d", lambda b, p, i: b["d"][:n] + (f(b, p, i),) + b["d"][n:] if n <= len(b["d"]) else b["d"])
        if k == 6:
            return f"let _s=b.d.remove({n})", put("d", lambda b, p, i: b["d"][:n] + b["d"][n + 1:])
        if k == 7:
            return f"b.d.truncate({n + 3})", put("d", lambda b, p, i: b["d"][:n + 3])
        if k == 8:
            return f"b.h.push(((i*7+{n})%11,b.t))", put("h", lambda b, p, i: b["h"] + (((i * 7 + n) % 11, b["t"]),))
        if k == 9:
            def pop(b, p, i, out):
                if b["h"]:
                    e = max(b["h"])
                    left = list(b["h"])
                    left.remove(e)
                    b["h"], b["t"] = tuple(left), e[1] + "h"
            return "match b.h.pop()\x7b\nsome(e)=>b.t=e.1+\"h\"\nnone=>\x7b\x7d\n\x7d", pop
        if k == 10:
            def pp(b, p, i, out):
                e = ((i + n) % 11, "pp")
                left = list(b["h"]) + [e]
                top = max(left)
                left.remove(top)
                b["h"] = tuple(left)
                b["t"] = top[1][-6:]
            return f"let e=b.h.push_pop(((i+{n})%11,\"pp\"))\nb.t=if e.1.len()>6\x7be.1[e.1.len()-6..e.1.len()]\x7delse\x7be.1\x7d", pp
        if k == 11:
            return f'b.m["{key}"]+=[{x}]', put("m", lambda b, p, i: assoc(b["m"], key, (look(b["m"], key) or ()) + (f(b, p, i),), True))
        if k == 12:
            x, f = f"p[{n}]", lambda b, p, i: p[n]
            return f'b.m.edit("{key}",[],|mut v|v.push({x}))', put("m", lambda b, p, i: assoc(b["m"], key, (look(b["m"], key) or ()) + (f(b, p, i),), True))
        if k == 13:
            def rem(b, p, i, out):
                v = look(b["m"], key)
                b["m"] = tuple(e for e in b["m"] if e[0] != key)
                if v is not None:
                    b["l"] = v
            return f'match b.m.remove("{key}")\x7b\nsome(v)=>b.l=v\nnone=>\x7b\x7d\n\x7d', rem
        if k == 14:
            def deep(b, p, i, out):
                v = look(b["m"], key)
                if v:
                    b["m"] = assoc(b["m"], key, (grown(v[0], i),) + v[1:], True)
            return f'if b.m.contains("{key}") and b.m["{key}"].len()>0\x7b\nchange(mut b.m["{key}"][0],i)\n\x7d', deep
        if k == 15:
            return f'b.m["{key}"]=b.l', put("m", lambda b, p, i: assoc(b["m"], key, b["l"], True))
        if k == 16:
            return f"let _o=b.o.insert((i+{n})%5,{x})", put("o", lambda b, p, i: assoc(b["o"], (i + n) % 5, f(b, p, i), False))
        if k == 17:
            return f"b.o.edit({n},mk(9),|mut v|v.xs.push(i))", put(
                "o", lambda b, p, i: assoc(b["o"], n, (lambda v: (v[0], v[1], v[2] + (i,)))(look(b["o"], n) or mk_n(9)), False))
        if k == 18:
            def rem(b, p, i, out):
                v = look(b["o"], n)
                b["o"] = tuple(e for e in b["o"] if e[0] != n)
                if v is not None:
                    b["a"] = (b["a"][0], v, b["a"][2])
            return f"match b.o.remove({n})\x7b\nsome(v)=>b.a[1]=v\nnone=>\x7b\x7d\n\x7d", rem
        if k == 19:
            return "let _x=b.x.insert(b.t)", put("x", lambda b, p, i: tuple(sorted(set(b["x"]) | {b["t"]})))
        if k == 20:
            return "let _x=b.x.remove(b.t)", put("x", lambda b, p, i: tuple(e for e in b["x"] if e != b["t"]))
        if k == 21:
            return f"b.a[(i+{n})%3]={x}", put("a", lambda b, p, i: swap_at(b["a"], (i + n) % 3, f(b, p, i)))
        if k == 22:
            return f"b.a[{n % 3}].xs.push(i)\nb.a[{n % 3}].s+=\"c\"", put("a", lambda b, p, i: swap_at(b["a"], n % 3, grown(b["a"][n % 3], i)))
        if k == 23:
            return f"b.b[(i+{n})%4]=(i*5+{n}).to[U8]()", put("b", lambda b, p, i: swap_at(b["b"], (i + n) % 4, i * 5 + n))
        if k == 24:
            return "b.c=b.b.to_bytes()", put("c", lambda b, p, i: b["b"])
        if k == 25:
            return "b.c=if b.c.len()>9\x7bb.c[2..5]\x7delse\x7bb.c.plus(b.b.to_bytes())\x7d", put("c", lambda b, p, i: b["c"][2:5] if len(b["c"]) > 9 else b["c"] + b["b"])
        if k == 26:
            return "b.t+=\"x\"\nif b.t.len()>9\x7b\nb.t=b.t[2..4]\n\x7d", put("t", lambda b, p, i: (b["t"] + "x")[2:4] if len(b["t"]) > 8 else b["t"] + "x")
        if k == 27:
            return "b.l=match b.l\x7b\n[]=>[mk(i)]\n[e]=>[e,e]\n[e,..q]=>if e.xs.len()>3\x7bq\x7delse\x7bq+[e]\x7d\n\x7d", put(
                "l", lambda b, p, i: (mk_n(i),) if not b["l"] else b["l"] * 2 if len(b["l"]) == 1 else b["l"][1:] if len(b["l"][0][2]) > 3 else b["l"][1:] + b["l"][:1])
        if k == 28:
            def lent(b, p, i, out):
                v = grown(grown(b["o"][0][1] if b["o"] and b["o"][0][0] == n else b["a"][n % 3], i), i)
                b["a"] = swap_at(b["a"], n % 3, v)
                out.append(f"w{len(v[2]) * 2 - 1}")
            return (f"var z=match b.o.entries()\x7b\n[e,.._q]=>if e.0=={n}\x7be.1\x7delse\x7bb.a[{n % 3}]\x7d\n[]=>b.a[{n % 3}]\n\x7d\nlet w=with_mut(mut z,|mut v|\x7b\nv.xs.push(i)\nv.s+=\"c\"\nv.xs.len()\n\x7d)\nb.a[{n % 3}]=z\nprint(\"w\x7bw\x7d\")", lent)
        if k == 29:
            return f"b.a[0]=with_own(own b.a[{n % 3}],|own v|\x7b\nv.xs.push(i)\nv\n\x7d)", put(
                "a", lambda b, p, i: ((b["a"][n % 3][0], b["a"][n % 3][1], b["a"][n % 3][2] + (i,)),) + b["a"][1:])
        if k == 30:
            return "b.l=b.d.to_list()\nif b.l.len()>8\x7b\nb.l.truncate(4)\n\x7d", put("l", lambda b, p, i: b["d"][:4] if len(b["d"]) > 8 else b["d"])
        if k == 31:
            return "b.l.sort_by(|v|v.xs.len())\nif b.l.len()>8\x7b\nb.l=b.l[1..5]\n\x7d", put(
                "l", lambda b, p, i: (lambda l: l[1:5] if len(l) > 8 else l)(tuple(sorted(b["l"], key=lambda v: len(v[2])))))
        if k == 32:
            return "if b.l.len()>0\x7b\nlet j=i%b.l.len()\nchange(mut b.l[j],i)\n\x7d", put("l", lambda b, p, i: swap_at(b["l"], i % len(b["l"]), grown(b["l"][i % len(b["l"])], i)) if b["l"] else ())
        return "print(h_b(b))", lambda b, p, i, out: out.append(h_b(b))
    text, funcs = BOXES, []
    for k in range(3):
        ops = [op() for _ in range(r.randrange(4, 9))]
        # `let` in each: a block of its own.
        body = "\n".join(f"if i%{w}!={w - 1}\x7b\n{o[0]}\n\x7d" for o, w in ((o, r.randrange(2, 6)) for o in ops))
        turns = [int(line.split("%")[1].split("!")[0]) for line in body.splitlines() if re.match(r"if i%\d!=\d\x7b$", line)]
        funcs.append((list(zip(turns, ops))))
        text += f"fn step{k}(mut b:B,p:List[N],i:Int)\x7b\n{body}\n\x7d\n"
    text += """var b=fresh()
let p=[mk(20),mk(21),mk(22),mk(23)]
var olds=[b]
for i in 0..40{
if i%3==0{
step0(mut b,p,i)
}else if i%3==1{
step1(mut b,p,i)
}else{
step2(mut b,p,i)
}
if i%4==1{
olds.push(b)
}
if i%7==6{
b=olds[i%olds.len()]
}
if i%11==10{
olds[i%olds.len()]=b
}
if i%13==5{
step1(mut olds[0],p,i)
}
}
for o in olds{
print(h_b(o))
}
print("{h_l(p)}")
"""
    out = []

    def step(k, b, p, i):
        for w, o in funcs[k]:
            if i % w != w - 1:
                o[1](b, p, i, out)
    b = {"d": (mk_n(1), mk_n(2)), "h": (), "m": (("a", (mk_n(3),)),), "o": (), "x": (), "a": (mk_n(4), mk_n(5), mk_n(6)), "b": (0,) * 4, "c": (1, 2), "t": "t", "l": (mk_n(7),)}
    p = tuple(mk_n(i) for i in range(20, 24))
    olds = [dict(b)]
    for i in range(40):
        step(i % 3, b, p, i)
        if i % 4 == 1:
            olds.append(dict(b))
        if i % 7 == 6:
            b = dict(olds[i % len(olds)])
        if i % 11 == 10:
            olds[i % len(olds)] = dict(b)
        if i % 13 == 5:
            step(1, olds[0], p, i)
    return text, "\n".join(out + [h_b(o) for o in olds] + [str(h_l(p))]) + "\n"


PADS = """struct V\x7b
s:Str
xs:List[Int]
\x7d
struct R\x7b
v:V
\x7d
impl Scope for R\x7b
fn exit(mut self)!stdio\x7b
print("r\x7bh(self.v)\x7d")
\x7d
\x7d
fn held(v:V)->R\x7b
R\x7bv:v\x7d
\x7d
fn mk(i:Int)->V\x7b
V\x7bs:"s\x7bi\x7d",xs:[i,i+1]\x7d
\x7d
fn h(v:V)->Str\x7b
"\x7bv.s\x7d\x7bv.xs\x7d"
\x7d
"""


class Leave(Exception):
    """A `return`."""


def pads(seed):
    """Small functions that change what their caller lent them, wait behind branches and in loops, and are likely to be inlined; `defer`s and `with`s read the variables
    when the task is cancelled at its first wait, its second... The model runs the same tree as a Python generator that is closed at the wait."""
    r = random.Random(seed * 7 + 3)

    def cond(c, w):
        return f"(i+{c})%{w}==0"

    def block(depth, level, main):
        out = []
        for _ in range(r.randrange(1, 4 if depth or not main and r.randrange(3) else 6)):
            k = r.randrange(22)
            c, w = r.randrange(4), r.randrange(2, 4)
            if k < 5:
                out.append(("wait",))
            elif k < 7:
                out.append(("push", c))
            elif k == 7:
                out.append(("add", "abcd"[c]))
            elif k == 8:
                out.append(("mpush", c))
            elif k == 9:
                out.append(("back",))
            elif k == 10:
                out.append(("give",))
            elif k == 11:
                out.append(("take",))
            elif k == 12:
                out.append(("print",))
            elif k == 13 and not main and depth:
                out.append(("return", c, w))
            elif k == 14:
                out.append(("defer", r.randrange(3), c))
            elif k in (15, 16) and depth < 2:
                out.append(("if", c, w, block(depth + 1, level, main), block(depth + 1, level, main) if r.randrange(2) else None))
            elif k == 17 and depth < 2:
                out.append(("for", r.randrange(1, 4), block(depth + 1, level, main)))
            elif k == 18 and depth < 2:
                out.append(("with", block(depth + 1, level, main)))
            elif level:
                out.append(("call", r.randrange(level), r.randrange(3), c))
            else:
                out.append(("wait",))
        return out

    def text(b):
        out = []
        for s in b:
            k = s[0]
            if k == "wait":
                out.append("task.yield_now()")
            elif k == "push":
                out.append(f"n.xs.push(i+{s[1]})")
            elif k == "add":
                out.append(f'n.s+="{s[1]}"')
            elif k == "mpush":
                out.append(f"m.push(i+{s[1]})")
            elif k == "back":
                out.append("n=p")
            elif k == "give":
                out.append("m=n.xs")
            elif k == "take":
                out.append("n.xs=m.take(3)")
            elif k == "print":
                out.append('print("p\x7bh(n)\x7d\x7bm\x7d")')
            elif k == "end":
                out.append('print("e\x7bh(n)\x7d\x7bm\x7d")')
            elif k == "return":
                out.append(f"if {cond(s[1], s[2])}\x7b\nreturn\n\x7d")
            elif k == "defer":
                out.append(['defer print("d\x7bh(n)\x7d\x7bm\x7d")', f"defer n.xs.push({s[2]})", f'defer m.push({s[2]})'][s[1]])
            elif k == "if":
                out.append(f"if {cond(s[1], s[2])}\x7b\n{text(s[3])}\n\x7d" + (f"else\x7b\n{text(s[4])}\n\x7d" if s[4] else ""))
            elif k == "for":
                out.append(f"for _j in 0..{s[1]}\x7b\n{text(s[2])}\n\x7d")
            elif k == "with":
                out.append(f"with held(n)\x7b\n{text(s[1])}\n\x7d")
            else:
                f, how, c = s[1:]
                out.append(("" if how != 1 else "let q=n\n") + f"g{f}(mut n,mut m,{['p', 'q', f'mk({c})'][how]},i+{c})")
        return "\n".join(out)

    leaves = [block(0, k, False) for k in range(4)]
    body = [("defer", 0, 0)] * r.randrange(2) + [("for", 2, block(1, 4, True)), ("call", r.randrange(4), r.randrange(3), 0), ("end",)]
    src = PADS + "".join(f"fn g{k}(mut n:V,mut m:List[Int],p:V,i:Int)\x7b\n{text(b)}\n\x7d\n" for k, b in enumerate(leaves))
    src += f"fn work(p:V,i:Int)\x7b\nvar n=p\nvar m=[i]\n{text(body)}\n\x7d\n"
    # With one thread the task has come to its wait `k` after `k` waits here.
    src += """let p=mk(50)
for k in 0..30\x7b
print("k\x7bk\x7d")
task.scope(|s|\x7b
let t=s.spawn(||work(p,k%5))
for _w in 0..k\x7b
task.yield_now()
\x7d
t.cancel()
\x7d)
\x7d
print(h(p))
"""

    out = []

    def show(v):
        return v[0] + str(list(v[1]))

    def go(b, e):
        """The statements of a block with its `defer`s, on the variables `e`; it yields at each wait."""
        later = []
        try:
            for s in b:
                k, i = s[0], e["i"]
                if k == "wait":
                    yield
                elif k == "push":
                    e["n"] = (e["n"][0], e["n"][1] + (i + s[1],))
                elif k == "add":
                    e["n"] = (e["n"][0] + s[1], e["n"][1])
                elif k == "mpush":
                    e["m"] += (i + s[1],)
                elif k == "back":
                    e["n"] = e["p"]
                elif k == "give":
                    e["m"] = e["n"][1]
                elif k == "take":
                    e["n"] = (e["n"][0], e["m"][:3])
                elif k == "print":
                    out.append("p" + show(e["n"]) + str(list(e["m"])))
                elif k == "end":
                    out.append("e" + show(e["n"]) + str(list(e["m"])))
                elif k == "return":
                    if (i + s[1]) % s[2] == 0:
                        raise Leave
                elif k == "defer":
                    later.append(s)
                elif k == "if":
                    if (i + s[1]) % s[2] == 0:
                        yield from go(s[3], e)
                    elif s[4]:
                        yield from go(s[4], e)
                elif k == "for":
                    for _ in range(s[1]):
                        yield from go(s[2], e)
                elif k == "with":
                    held = e["n"]
                    try:
                        yield from go(s[1], e)
                    finally:
                        out.append("r" + show(held))
                else:
                    c = s[3]
                    inner = {"n": e["n"], "m": e["m"], "p": [e["p"], e["n"], (f"s{c}", (c, c + 1))][s[2]], "i": i + c}
                    try:
                        yield from go(leaves[s[1]], inner)
                    except Leave:
                        pass
                    # A call that a cancel cuts gives nothing back.
                    e["n"], e["m"] = inner["n"], inner["m"]
        finally:
            for s in reversed(later):
                if s[1] == 0:
                    out.append("d" + show(e["n"]) + str(list(e["m"])))
                elif s[1] == 1:
                    e["n"] = (e["n"][0], e["n"][1] + (s[2],))
                else:
                    e["m"] += (s[2],)

    def work(i):
        e = {"n": ("s50", (50, 51)), "m": (i,), "p": ("s50", (50, 51)), "i": i}
        yield from go(body, e)
    for k in range(30):
        out.append(f"k{k}")
        t = work(k % 5)
        for _ in range(k):
            if next(t, 1) == 1:
                break
        t.close()
    return src, "\n".join(out + ["s50[50, 51]"]) + "\n"


def run(cmd, cwd, env=None, timeout=60):
    try:
        p = subprocess.run(cmd, capture_output=True, text=True, timeout=timeout, cwd=cwd, env=env, stdin=subprocess.DEVNULL)
    except subprocess.TimeoutExpired:
        return ("timeout", "", "")
    err = [x for x in p.stderr.splitlines() if x.startswith("error")]
    return (p.returncode, p.stdout, err[0] if err else "")


def one(a, seed):
    src = os.path.join(a.work, f"owners-{seed}.sq")
    text, want = pads(seed) if a.pads else boxes(seed) if a.boxes else program(seed, a.waits)
    with open(src, "w", newline="\n") as f:
        f.write(text)
    bad = []
    ways = [("native", [], {}), ("no-opt", ["--no-opt"], {})]
    if a.boxed:
        ways += [("boxed", ["--no-flat-lists"], {}), ("boxed-no-opt", ["--no-flat-lists", "--no-opt"], {})]
    if a.split:
        ways.append(("split", [], {"SIQ_SPLIT": "1"}))
    for tag, flags, extra in ways:
        exe = os.path.join(a.work, f"owners-{seed}-{tag}{EXE}")
        env = dict(os.environ, **extra)
        if a.quarantine:
            env["SIQ_QUARANTINE"] = "1"
        b = run([a.siq, "build", src, "-o", exe, "--check-leaks"] + flags, a.work, env, 300)
        if b[0] != 0:
            bad.append(f"{tag}: build {b[0]} {b[2][:200]}")
            continue
        for threads in ("1", "2", "8") if a.waits else ("",):
            env = dict(os.environ, SIQ_THREADS=threads) if threads else None
            how = f"{tag} on {threads}" if threads else tag
            got = run([exe], a.work, env)
            # The lines of tasks on several threads come in any order.
            if got[0] != 0 or sorted(got[1].splitlines()) != sorted(want.splitlines()) or not a.waits and got[1] != want:
                bad.append(f"{how}: status {got[0]} {got[2][:100]}{'' if got[1] == want else ' other lines'}")
            if a.waits:
                got = run([exe, "cancel"], a.work, env)
                if got[0] != 0:
                    bad.append(f"{how}, cancelled: status {got[0]} {got[2][:100]}")
        os.remove(exe)
    for tag, flags in (("wasm", []), ("wasm-no-opt", ["--no-opt"])) if a.wasm else ():
        mod = os.path.join(a.work, f"owners-{seed}-{tag}.wasm")
        b = run([a.siq, "build", src, "--target", "wasm", "-o", mod, "--check-leaks"] + flags, a.work, timeout=300)
        got = run(["node", "--no-warnings", NODE, mod], a.work) if b[0] == 0 else b
        if got[0] != 0 or sorted(got[1].splitlines()) != sorted(want.splitlines()):
            bad.append(f"{tag}: status {got[0]} {got[2][:200]}{'' if got[1] == want else ' other lines'}")
        if b[0] == 0:
            os.remove(mod)
    if a.interp:
        for tag, flags in (("interp", []), ("interp-no-opt", ["--no-opt"])):
            got = run([a.siq, "run", src] + flags, a.work, timeout=300)
            if got[0] != 0 or sorted(got[1].splitlines()) != sorted(want.splitlines()):
                bad.append(f"{tag}: status {got[0]} {got[2][:100]}{'' if got[1] == want else ' other lines'}")
    if not bad and not a.keep:
        os.remove(src)
    return bad


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--siq")
    ap.add_argument("--work")
    ap.add_argument("--seeds", nargs=2, type=int, default=[1, 50])
    ap.add_argument("--jobs", type=int, default=4)
    for x in ("boxed", "split", "wasm", "interp", "quarantine", "keep", "waits", "boxes", "pads"):
        ap.add_argument("--" + x, action="store_true")
    ap.add_argument("--print", type=int, dest="show")
    a = ap.parse_args()
    if a.show is not None:
        text, want = pads(a.show) if a.pads else boxes(a.show) if a.boxes else program(a.show, a.waits)
        print(text + "".join(f"// {x}\n" for x in want.splitlines()), end="")
        return 0
    a.siq, a.work = os.path.abspath(a.siq), os.path.abspath(a.work)
    os.makedirs(a.work, exist_ok=True)
    seeds = range(a.seeds[0], a.seeds[0] + a.seeds[1])
    found = 0
    with ThreadPoolExecutor(a.jobs) as pool:
        for seed, bad in zip(seeds, pool.map(lambda s: one(a, s), seeds)):
            for b in bad:
                print(f"seed {seed}: {b}", flush=True)
            found += bool(bad)
    print(f"{a.seeds[1]} programs, {found} findings")
    return 1 if found else 0


if __name__ == "__main__":
    sys.exit(main())
