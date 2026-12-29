"""Random programs with two and more names of one struct that is changed in place through `mut` places, run everywhere.

    python names.py --siq PATH --work DIR --seeds FIRST COUNT [--jobs N] [--flat] [--interp] [--keep]
    python names.py --print SEED

A program is made from the seed alone. Its values are a struct with two lists, a number and a text (`B`), a struct that holds one, a list of them and a map of
them (`O`), and lists of numbers and of `B`. Its functions take them as `mut`, `own` and borrowed parameters and make other names of them (`let k = b`, a list
that holds a `B`, a closure, a `Shared` list, a channel's task), change one through a place (`b.xs.push(e)`, `o.bs[1].xs = l`, `g(mut o.inn.ys, k)`), drop names
(`held.clear()`, an `own` argument), read a struct between the read of a field and its store (`var t = b.xs`, `t.push(size(b))`, `b.xs = t`), and in some
programs wait in the middle (`task.yield_now()`), in tasks of which some are cancelled where they wait.

The generator runs every program itself, on values that are always copied, so the lines it expects come from no part of the compiler (the interpreter runs the
same reference counting pass as native code). Native code, with and without the optimizer (and with `--flat-lists` under `--flat`), is built with
`--check-leaks`: it must print those lines and end with status 0, that is, with every object released. `--interp` runs the interpreter too. A finding is the
file `DIR/names-SEED.sq` and a line on standard output. Nothing is downloaded; the scratch files are in DIR.
"""
import argparse
import copy
import os
import random
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor

EXE = ".exe" if os.name == "nt" else ""
MOD = 1000003

HEAD = """struct B{
xs:List[Int]
c:Int
ys:List[Int]
nm:Str
}
struct O{
t:Int
inn:B
bs:List[B]
m:Map[Int,B]
}
fn mkb(n:Int)->B{
B{xs:[n,n+1],c:n,ys:[n],nm:"b{n}"}
}
fn mko(n:Int)->O{
var m:Map[Int,B]=Map.new()
m.insert(0,mkb(n+3))
m.insert(1,mkb(n+4))
O{t:n,inn:mkb(n),bs:[mkb(n+1),mkb(n+2)],m:m}
}
fn suml(l:List[Int])->Int{
var h=l.len()
for x in l{
h=(h*31+x+7)%1000003
}
h
}
fn sumb(b:B)->Int{
(suml(b.xs)*7+suml(b.ys)*5+b.c+b.nm.len())%1000003
}
fn sumh(l:List[B])->Int{
var h=l.len()
for x in l{
h=(h*31+sumb(x))%1000003
}
h
}
fn sumo(o:O)->Int{
(o.t+sumb(o.inn)*3+sumh(o.bs)*5+sumb(o.m[0])*11+sumb(o.m[1])*13)%1000003
}
fn keepb(b:B,z:Shared[List[B]])->Int{
z.update(|l|l+[b])
b.xs.len()
}
"""

SUM = {"L": "suml", "B": "sumb", "H": "sumh", "O": "sumo"}
TY = {"I": "Int", "L": "List[Int]", "B": "B", "H": "List[B]", "O": "O"}


def mkb(n):
    return {"xs": [n, n + 1], "c": n, "ys": [n], "nm": len(f"b{n}")}


def mko(n):
    return {"t": n, "inn": mkb(n), "bs": [mkb(n + 1), mkb(n + 2)], "m": [mkb(n + 3), mkb(n + 4)]}


def digest(t, v):
    if t == "I":
        return v
    if t == "L":
        h = len(v)
        for x in v:
            h = (h * 31 + x + 7) % MOD
        return h
    if t == "B":
        return (digest("L", v["xs"]) * 7 + digest("L", v["ys"]) * 5 + v["c"] + v["nm"]) % MOD
    if t == "H":
        h = len(v)
        for x in v:
            h = (h * 31 + digest("B", x)) % MOD
        return h
    return (v["t"] + digest("B", v["inn"]) * 3 + digest("H", v["bs"]) * 5 + digest("B", v["m"][0]) * 11 + digest("B", v["m"][1]) * 13) % MOD


# A place is (variable, [step, ..]) with a step that is a field's name or an index; its text and its type.
def text_of(place):
    s = place[0]
    for p in place[1]:
        s += f"[{p}]" if isinstance(p, int) else f".{p}"
    return s


def read(env, place):
    v = env[place[0]]
    for p in place[1]:
        v = v[p]
    return v


def write(env, place, new):
    if not place[1]:
        env[place[0]] = new
        return
    v = env[place[0]]
    for p in place[1][:-1]:
        v = v[p]
    v[place[1][-1]] = new


def parts(t):
    """The places inside a value of type `t`: (steps, type)."""
    if t == "B":
        return [(["xs"], "L"), (["ys"], "L"), (["c"], "I")]
    if t == "O":
        out = [(["t"], "I"), (["inn"], "B"), (["bs"], "H"), (["bs", 0], "B"), (["bs", 1], "B"), (["m", 0], "B"), (["m", 1], "B")]
        for at in (["inn"], ["bs", 0], ["bs", 1], ["m", 0], ["m", 1]):
            out += [(at + s, x) for s, x in parts("B")]
        return out
    return []


class Fn:
    def __init__(self, name, params, waits, deep):
        self.name = name
        self.params = params  # (name, mode, type)
        self.waits = waits
        self.deep = deep  # calls itself `d` times first, so that it is not copied into its callers
        self.body = []


class Prog:
    def __init__(self, seed):
        self.r = random.Random(seed * 7919 + 17)
        r = self.r
        self.waits = r.random() < 0.35
        self.fns = []
        self.n = 0
        for k in range(r.choice([3, 4, 5, 6])):
            params = []
            for j in range(r.choice([1, 2, 2, 3, 3])):
                mode = r.choice(["mut", "mut", "", "", "own"]) if j else "mut"
                params.append((f"p{j}", mode, r.choice("LBBBHO" if mode == "mut" else "BBBHOL")))
            f = Fn(f"f{k}", params, self.waits and r.random() < 0.6, r.random() < 0.4)
            scope = [(n, t, m == "mut") for n, m, t in params]
            f.body = self.block(scope, r.choice([2, 3, 4, 5]), 0, f)
            self.fns.append(f)
        # what `work` starts from, and its steps
        self.main = Fn("work", [], self.waits, False)
        scope = [("b", "B", True), ("o", "O", True), ("h", "H", True)]
        self.main.body = self.block(scope, r.choice([5, 7, 9]), 0, self.main)
        self.rounds = r.choice([1, 2, 3])

    def name(self, p):
        self.n += 1
        return f"{p}{self.n}"

    def places(self, scope, t=None, mutable=False):
        out = []
        for n, ty, m in scope:
            if mutable and not m:
                continue
            for steps, x in [([], ty)] + parts(ty):
                if t is None or x == t:
                    out.append(((n, steps), x))
        return out

    def int(self, scope, depth=0):
        """A number: ("n", k), ("len", place), ("get", place), ("sum", type, place), ("keep", place), ("add", a, b)."""
        r = self.r
        c = r.random()
        if c < 0.25 or depth > 1:
            return ("n", r.randrange(100))
        if c < 0.4:
            p = self.places(scope, "L")
            return ("len", r.choice(p)[0]) if p else ("n", 3)
        if c < 0.75:
            p = [x for x in self.places(scope) if x[1] != "I"]
            pl, t = r.choice(p)
            return ("sum", t, pl)
        if c < 0.9:
            p = self.places(scope, "B")
            return ("keep", r.choice(p)[0]) if p else ("n", 4)
        return ("add", self.int(scope, depth + 1), self.int(scope, depth + 1))

    def value(self, scope, t):
        """A value of type `t`: a place, or a new one."""
        r = self.r
        p = self.places(scope, t)
        if p and r.random() < 0.8:
            return ("at", r.choice(p)[0])
        if t == "L":
            return ("list", [r.randrange(50) for _ in range(r.randrange(3))])
        if t == "H":
            return ("hs", [r.randrange(50), r.randrange(50)])
        return ("mk", t, r.randrange(50))

    def call(self, scope, me):
        r = self.r
        fs = [f for f in self.fns if me.waits or not f.waits]
        r.shuffle(fs)
        for f in fs:
            args = []
            used = set()
            for _, mode, t in f.params:
                if mode == "mut":
                    p = [x[0] for x in self.places(scope, t, True) if x[0][0] not in used]
                    if not p:
                        break
                    pl = r.choice(p)
                    used.add(pl[0])
                    args.append(("at", pl))
                else:
                    args.append(None)
            else:
                # The other arguments may be of the struct that a `mut` one is a part of when they are names of their own.
                rest = [s for s in scope if s[0] not in used]
                for j, (_, mode, t) in enumerate(f.params):
                    if args[j] is None:
                        a = self.value(rest, t)
                        if mode == "own":
                            # what is handed over cannot be used any more, so it is a name made for this
                            a = ("own", a, self.name("w"))
                        args[j] = a
                return ("call", f, args)
        return None

    def block(self, scope, count, depth, me):
        r = self.r
        scope = list(scope)
        out = []
        for _ in range(count):
            c = r.random()
            if c < 0.2:
                # another name of a part
                pl, t = r.choice([x for x in self.places(scope) if x[1] != "I"])
                k = self.name("k")
                var = r.random() < 0.35
                out.append(("let", k, pl, var))
                scope.append((k, t, var))
            elif c < 0.34:
                p = self.places(scope, "L", True)
                if p:
                    out.append(("push", r.choice(p)[0], self.int(scope)))
            elif c < 0.42:
                # a field read, the struct looked at, the field stored
                p = [x for x in self.places(scope, "L", True) if x[0][1]]
                if p:
                    pl = r.choice(p)[0]
                    k = self.name("t")
                    steps = [("let", k, pl, True), ("push", (k, []), self.int(scope))]
                    look = ("acc", self.int(scope))
                    steps.insert(r.choice([1, 2]), look)
                    if r.random() < 0.3:
                        steps.append(("acc", self.int(scope)))
                    out += steps + [("set", pl, ("at", (k, [])))]
                    if r.random() < 0.5:
                        scope.append((k, "L", True))
            elif c < 0.52:
                p = [x for x in self.places(scope, None, True) if x[1] != "I" and x[0][1]]
                if p:
                    pl, t = r.choice(p)
                    if t == "H":
                        continue
                    out.append(("set", pl, self.value(scope, t)))
            elif c < 0.57:
                p = self.places(scope, "I", True)
                if p:
                    out.append(("inc", r.choice(p)[0], r.randrange(9)))
            elif c < 0.62:
                p = [x for x in scope if x[1] == "H" and x[2]]
                b = self.places(scope, "B")
                if p and b:
                    out.append(("pushb", (r.choice(p)[0], []), r.choice(b)[0]))
            elif c < 0.67:
                # a list that holds names, emptied before or after a change
                b = self.places(scope, "B")
                if b:
                    k = self.name("h")
                    out.append(("hold", k, [r.choice(b)[0] for _ in range(r.choice([2, 2, 3]))]))
                    if r.random() < 0.7:
                        scope.append((k, "H", True))
            elif c < 0.72:
                k = self.name("g")
                pl, t = r.choice([x for x in self.places(scope) if x[1] != "I" and not (x[0][0].startswith("p") and me is None)])
                n = self.name("k")
                out.append(("clos", k, n, pl, t, self.block(scope, 1, 2, me) if depth < 2 else []))
            elif c < 0.8 and depth < 2:
                cond = self.int(scope)
                out.append(("if", cond, self.block(scope, r.choice([1, 2]), depth + 1, me), self.block(scope, r.choice([0, 1]), depth + 1, me)))
            elif c < 0.84 and depth < 1:
                out.append(("for", self.name("i"), r.choice([2, 3]), self.block(scope, r.choice([1, 2]), depth + 1, me)))
            elif c < 0.87 and me.waits:
                out.append(("yield",))
            else:
                x = self.call(scope, me)
                if x:
                    out.append(x)
        return out

    # ---- the text

    def int_text(self, e):
        k = e[0]
        if k == "n":
            return str(e[1])
        if k == "len":
            return text_of(e[1]) + ".len()"
        if k == "sum":
            return f"{SUM[e[1]]}({text_of(e[2])})"
        if k == "keep":
            return f"keepb({text_of(e[1])},z)"
        return f"({self.int_text(e[1])}+{self.int_text(e[2])})"

    def value_text(self, v):
        k = v[0]
        if k == "own":
            return self.value_text(v[1])
        if k == "at":
            return text_of(v[1])
        if k == "list":
            return "[" + ",".join(map(str, v[1])) + "]"
        if k == "hs":
            return "[" + ",".join(f"mkb({n})" for n in v[1]) + "]"
        return f"mk{v[1].lower()}({v[2]})"

    def lines(self, body, w):
        for s in body:
            k = s[0]
            if k == "let":
                w(f"{'var' if s[3] else 'let'} {s[1]}={text_of(s[2])}")
            elif k == "push":
                w(f"{text_of(s[1])}.push({self.int_text(s[2])})")
            elif k == "acc":
                w(f"acc=(acc*31+{self.int_text(s[1])})%{MOD}")
            elif k == "set":
                w(f"{text_of(s[1])}={self.value_text(s[2])}")
            elif k == "inc":
                w(f"{text_of(s[1])}+={s[2]}")
            elif k == "pushb":
                w(f"{text_of(s[1])}.push({text_of(s[2])})")
            elif k == "hold":
                w(f"var {s[1]}=[{','.join(text_of(p) for p in s[2])}]")
            elif k == "clos":
                w(f"let {s[2]}={text_of(s[3])}")
                w(f"let {s[1]}=||{SUM[s[4]]}({s[2]})")
                self.lines(s[5], w)
                w(f"acc=(acc*31+{s[1]}())%{MOD}")
            elif k == "if":
                w(f"if {self.int_text(s[1])}%2==0{{")
                self.lines(s[2], w)
                if s[3]:
                    w("}else{")
                    self.lines(s[3], w)
                w("}")
            elif k == "for":
                w(f"for _{s[1]} in 0..{s[2]}{{")
                self.lines(s[3], w)
                w("}")
            elif k == "yield":
                w("task.yield_now()")
            elif k == "call":
                args = []
                for (_, mode, _), a in zip(s[1].params, s[2]):
                    t = self.value_text(a)
                    if mode == "mut":
                        t = "mut " + t
                    elif mode == "own":
                        w(f"let {a[2]}={t}")
                        t = "own " + a[2]
                    args.append(t)
                if s[1].deep:
                    args.append("2")
                w(f"acc=(acc*31+{s[1].name}({','.join(args + ['z'])}))%{MOD}")

    def text(self):
        out = [HEAD.rstrip("\n")]
        w = out.append
        for f in self.fns + [self.main]:
            mark = "!async" if f.waits else ""
            ps = [f"{'mut ' if m == 'mut' else 'own ' if m == 'own' else ''}{n}:{TY[t]}" for n, m, t in f.params]
            if f.deep:
                ps.append("d:Int")
            if f is self.main:
                w(f"fn work(n:Int)->Int{mark}{{")
                w("let z=Shared.new([mkb(1)])")
                w("var b=mkb(n)")
                w("var o=mko(n+5)")
                w("var h=[mkb(n+20),b]")
            else:
                w(f"fn {f.name}({','.join(ps + ['z:Shared[List[B]]'])})->Int{mark}{{")
            w("var acc=1")
            if f.deep:
                w("if d>0{")
                args = [("mut " if m == "mut" else "own " if m == "own" else "") + n for n, m, _ in f.params]
                w(f"return {f.name}({','.join(args + ['d-1', 'z'])})")
                w("}")
            if f is self.main:
                w(f"for _r in 0..{self.rounds}{{")
            self.lines(f.body, w)
            if f is self.main:
                w("acc=(acc*31+sumb(b)+sumo(o)+sumh(h))%1000003")
                w("}")
                w("(acc*31+sumh(z.get()))%1000003")
            else:
                for n, m, t in f.params:
                    if m == "mut" and self.r.random() < 0.3:
                        w(f"acc=(acc*31+{SUM[t]}({n}))%{MOD}")
                        f.body.append(("acc", ("sum", t, (n, []))))
                w("acc")
            w("}")
        w("fn main(){")
        if self.waits:
            w("task.scope(|s|{")
            w("var hs=[]")
            w("var cs=[]")
            w("for i in 0..6{")
            w("hs.push(s.spawn(||work(i)))")
            w("cs.push(s.spawn(||work(i+50)))")
            w("}")
            w("for i in 0..6{")
            w("for _k in 0..i{")
            w("task.yield_now()")
            w("}")
            w("cs[i].cancel()")
            w("}")
            w("for h in hs{")
            w('print("{h.join()}")')
            w("}")
            w("})")
        else:
            w("for i in 0..3{")
            w('print("{work(i)}")')
            w("}")
        w("}")
        return "\n".join(out) + "\n"

    # ---- the expected lines: every read is a copy

    def int_run(self, e, env):
        k = e[0]
        if k == "n":
            return e[1]
        if k == "len":
            return len(read(env, e[1]))
        if k == "sum":
            return digest(e[1], read(env, e[2]))
        if k == "keep":
            b = read(env, e[1])
            env["z"].append(copy.deepcopy(b))
            return len(b["xs"])
        a = self.int_run(e[1], env)
        return a + self.int_run(e[2], env)

    def value_run(self, v, env):
        k = v[0]
        if k == "own":
            return self.value_run(v[1], env)
        if k == "at":
            return copy.deepcopy(read(env, v[1]))
        if k == "list":
            return list(v[1])
        if k == "hs":
            return [mkb(n) for n in v[1]]
        return mkb(v[2]) if v[1] == "B" else mko(v[2])

    def run(self, body, env):
        for s in body:
            self.fuel -= 1
            if self.fuel < 0:
                raise TooLong()
            k = s[0]
            if k == "let":
                env[s[1]] = copy.deepcopy(read(env, s[2]))
            elif k == "push":
                x = self.int_run(s[2], env)
                read(env, s[1]).append(x)
            elif k == "acc":
                env["acc"] = (env["acc"] * 31 + self.int_run(s[1], env)) % MOD
            elif k == "set":
                write(env, s[1], self.value_run(s[2], env))
            elif k == "inc":
                write(env, s[1], read(env, s[1]) + s[2])
            elif k == "pushb":
                x = copy.deepcopy(read(env, s[2]))
                read(env, s[1]).append(x)
            elif k == "hold":
                env[s[1]] = [copy.deepcopy(read(env, p)) for p in s[2]]
            elif k == "clos":
                env[s[2]] = copy.deepcopy(read(env, s[3]))
                self.run(s[5], env)
                env["acc"] = (env["acc"] * 31 + digest(s[4], env[s[2]])) % MOD
            elif k == "if":
                self.run(s[2] if self.int_run(s[1], env) % 2 == 0 else s[3], env)
            elif k == "for":
                for _ in range(s[2]):
                    self.run(s[3], env)
            elif k == "call":
                inner = {"acc": 1, "z": env["z"]}
                for (n, _, _), a in zip(s[1].params, s[2]):
                    inner[n] = self.value_run(a, env)
                self.run(s[1].body, inner)
                for (n, m, _), a in zip(s[1].params, s[2]):
                    if m == "mut":
                        write(env, a[1], inner[n])
                env["acc"] = (env["acc"] * 31 + inner["acc"]) % MOD
            if k in ("push", "pushb", "call") and self.size(env) > 4000:
                raise TooLong()

    def size(self, env):
        return len(env["z"]) + sum(len(v) for v in env.values() if isinstance(v, list))

    def expected(self):
        out = []
        for n in range(6 if self.waits else 3):
            self.fuel = 6000
            b = mkb(n)
            env = {"acc": 1, "z": [mkb(1)], "b": b, "o": mko(n + 5), "h": [mkb(n + 20), copy.deepcopy(b)]}
            for _ in range(self.rounds):
                self.run(self.main.body, env)
                env["acc"] = (env["acc"] * 31 + digest("B", env["b"]) + digest("O", env["o"]) + digest("H", env["h"])) % MOD
            out.append(str((env["acc"] * 31 + digest("H", env["z"])) % MOD))
        return "\n".join(out) + "\n"


class TooLong(Exception):
    pass


def program(seed):
    """The text of the program of `seed` and what it prints; a program that would grow too much gives way to the next draw."""
    for k in range(100):
        p = Prog(seed * 100 + k)
        text = p.text()
        try:
            return text, p.expected()
        except TooLong:
            continue
    raise RuntimeError(f"seed {seed}: no program")


def run(cmd, cwd, env=None, timeout=60):
    try:
        p = subprocess.run(cmd, capture_output=True, text=True, timeout=timeout, cwd=cwd, env=env)
    except subprocess.TimeoutExpired:
        return ("timeout", "", "")
    err = [x for x in p.stderr.splitlines() if x.startswith("error")]
    return (p.returncode, p.stdout, err[0] if err else "")


def one(a, seed):
    src = os.path.join(a.work, f"names-{seed}.sq")
    text, want = program(seed)
    with open(src, "w", newline="\n") as f:
        f.write(text)
    bad = []
    ways = [("native", []), ("no-opt", ["--no-opt"])]
    if a.flat:
        ways += [("flat", ["--flat-lists"]), ("flat-no-opt", ["--flat-lists", "--no-opt"])]
    for tag, flags in ways:
        exe = os.path.join(a.work, f"names-{seed}-{tag}{EXE}")
        b = run([a.siq, "build", src, "-o", exe, "--check-leaks"] + flags, a.work, timeout=300)
        if b[0] != 0:
            bad.append(f"{tag}: build {b[0]} {b[2][:200]}")
            continue
        for threads in ("1", "4") if "task.scope" in text else ("1",):
            got = run([exe], a.work, dict(os.environ, SIQ_THREADS=threads))
            if got[:2] != (0, want):
                bad.append(f"{tag} threads={threads}: status {got[0]} {got[2][:100]}{'' if got[1] == want else ' other lines'}")
        os.remove(exe)
    if a.interp:
        for tag, flags in (("interp", []), ("interp-no-opt", ["--no-opt"])):
            got = run([a.siq, "run", src] + flags, a.work, timeout=300)
            if got[:2] != (0, want):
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
    ap.add_argument("--flat", action="store_true")
    ap.add_argument("--interp", action="store_true")
    ap.add_argument("--keep", action="store_true")
    ap.add_argument("--print", type=int, dest="show")
    a = ap.parse_args()
    if a.show is not None:
        text, want = program(a.show)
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
