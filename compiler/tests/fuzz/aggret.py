"""Random programs whose functions return small plain aggregates (9.739: tuples, structs, `Opt`, `Res` and user enums of numbers, `Bool` and `Char`
that the code generator returns in registers), run everywhere.

    python aggret.py --siq PATH --work DIR --seeds FIRST COUNT [--keep]

A program is made from the seed alone: types (tuples of two to four parts of `Int`, `Float` and `Bool` in any order, structs, enums with payloads, `Opt`
and `Res`), a producer for each (its fields computed from the parameters, a branch chooses the variant, some producers have eleven or more parameters or
recurse), a consumer for each, and a `main` that calls the producers directly, nested in each other, through a function value and a closure, keeps a result
alive across other calls, and prints. The interpreter without the optimizer is the oracle; the interpreter with it, native code with and without the
optimizer, with `--check-leaks`, with `--verify-regs` and with `SIQ_NO_REGRET=1` must give the same standard output and status.
A finding is the file `DIR/aggret-SEED.sq` and a line on standard output. Nothing is downloaded; the scratch files are in DIR.
"""
import argparse
import os
import random
import subprocess
import sys

EXE = ".exe" if os.name == "nt" else ""


def program(seed):
    r = random.Random(seed * 104729 + 7)
    out = []
    w = out.append
    shapes = []  # (kind, name, spec)
    nshape = r.randint(4, 8)
    for i in range(nshape):
        kind = r.choice(["tuple", "tuple", "struct", "enum", "opt", "res"])
        if kind in ("tuple", "struct"):
            n = r.randint(2, 4)
            parts = [r.choice(["Int", "Float", "Bool", "Int", "Float"]) for _ in range(n)]
            shapes.append((kind, f"S{i}", parts))
        elif kind == "enum":
            vs = []
            for j in range(r.randint(2, 4)):
                k = r.randint(0, 3)
                vs.append([r.choice(["Int", "Float", "Bool"]) for _ in range(k)])
            # keep each variant at most three payload words and the union at most three words per class
            shapes.append((kind, f"E{i}", vs))
        elif kind == "opt":
            shapes.append((kind, f"O{i}", [r.choice(["Int", "Float", "Bool"])]))
        else:
            shapes.append((kind, f"R{i}", [r.choice(["Int", "Float"]), r.choice(["Int", "Bool"])]))

    def ty(sh):
        k, n, p = sh
        if k == "tuple":
            return "(" + ", ".join(p) + ")"
        if k in ("struct", "enum"):
            return n
        if k == "opt":
            return f"Opt[{p[0]}]"
        return f"Res[{p[0]}, {p[1]}]"

    for k, n, p in shapes:
        if k == "struct":
            w(f"struct {n} {{ " + ", ".join(f"f{j}: {t}" for j, t in enumerate(p)) + " }")
        elif k == "enum":
            vs = []
            for j, v in enumerate(p):
                vs.append(f"V{j}" + (("(" + ", ".join(v) + ")") if v else ""))
            w(f"enum {n} {{ " + ", ".join(vs) + " }")

    def iexp(depth=0):
        c = r.randrange(6)
        if c == 0 or depth > 1:
            return r.choice(["a", "b % 7", "(a + 3)", "k", "(k * 2)", "t", str(r.randint(0, 9))])
        if c == 1:
            return f"({iexp(depth + 1)} + {iexp(depth + 1)})"
        if c == 2:
            return f"({iexp(depth + 1)} - {iexp(depth + 1)})"
        if c == 3:
            return f"({iexp(depth + 1)} * 3 % 11)"
        return r.choice(["a", "k", "(a % 5)"])

    def fexp(depth=0):
        c = r.randrange(5)
        if c == 0 or depth > 1:
            return r.choice(["x", "(x * 0.5)", "y", "(y + 1.25)", f"{r.randint(0, 9)}.5", "a.to[Float]()", "t.to[Float]()"])
        if c == 1:
            return f"({fexp(depth + 1)} + {fexp(depth + 1)})"
        if c == 2:
            return f"({fexp(depth + 1)} - {fexp(depth + 1)})"
        return f"({fexp(depth + 1)} * 0.75)"

    def bexp():
        return r.choice(["(a > 3)", "(k % 2 == 0)", "(x > 2.0)", "(a < b)", "true", "false"])

    def val(t):
        return {"Int": iexp, "Float": fexp, "Bool": bexp}[t]()

    # producers: fn mkI(a: Int, b: Int, x: Float, y: Float, k: Int) -> T
    for i, sh in enumerate(shapes):
        k, n, p = sh
        extra = ""
        if r.random() < 0.2:
            extra = ", " + ", ".join(f"e{j}: Int" for j in range(8))
        w(f"fn mk{i}(a: Int, b: Int, x: Float, y: Float, k: Int{extra}) -> {ty(sh)} {{")
        w("  var t = 0")
        w("  for j in 0..(k % 3 + 1) {\n    t = t + j * a\n  }")
        if r.random() < 0.15 and extra:
            w("  let q = a + e0 + e1 + e2 + e3 + e4 + e5 + e6 + e7")
            w("  t = t + q % 3")
        if k == "tuple":
            w("  (" + ", ".join(val(t) for t in p) + ")")
        elif k == "struct":
            w(f"  {n} {{ " + ", ".join(f"f{j}: {val(t)}" for j, t in enumerate(p)) + " }")
        elif k == "enum":
            w("  let s = (a + k) % " + str(len(p)))
            for j, v in enumerate(p):
                pre = "if" if j == 0 else "} else if"
                cond = f"s == {j}" if j < len(p) - 1 else None
                body = f"V{j}" + (("(" + ", ".join(val(t) for t in v) + ")") if v else "")
                if cond is None:
                    w(f"  }} else {{\n    {body}\n  }}")
                else:
                    w(f"  {pre} {cond} {{\n    {body}")
        elif k == "opt":
            w(f"  if (a + k) % 3 == 0 {{\n    none\n  }} else {{\n    some({val(p[0])})\n  }}")
        else:
            w(f"  if (a + k) % 3 == 0 {{\n    err({val(p[1])})\n  }} else {{\n    ok({val(p[0])})\n  }}")
        w("}")

    # consumers: fn useI(v: T) -> Float
    def part_f(t, e):
        return {"Int": f"{e}.to[Float]()", "Float": e, "Bool": f"(if {e} {{ 1.0 }} else {{ 0.0 }})"}[t]

    for i, sh in enumerate(shapes):
        k, n, p = sh
        w(f"fn use{i}(v: {ty(sh)}) -> Float {{")
        if k == "tuple":
            w("  " + " + ".join(part_f(t, f"v.{j}") for j, t in enumerate(p)))
        elif k == "struct":
            w("  " + " + ".join(part_f(t, f"v.f{j}") for j, t in enumerate(p)))
        elif k == "enum":
            w("  match v {")
            for j, v in enumerate(p):
                names = [f"p{m}" for m in range(len(v))]
                pat = f"V{j}" + (("(" + ", ".join(names) + ")") if v else "")
                body = " + ".join([f"{j}.5"] + [part_f(t, nm) for t, nm in zip(v, names)])
                w(f"    {pat} => {body}")
            w("  }")
        elif k == "opt":
            w(f"  match v {{\n    some(q) => {part_f(p[0], 'q')} + 0.5\n    none => -1.5\n  }}")
        else:
            w(f"  match v {{\n    ok(q) => {part_f(p[0], 'q')} + 0.25\n    err(e) => {part_f(p[1], 'e')} - 3.0\n  }}")
        w("}")

    # a recursive producer over the first tuple-like shape
    w("fn rec(n: Int, x: Float) -> (Int, Float) {")
    w("  if n <= 0 {\n    (1, x)\n  } else {\n    let r = rec(n - 1, x * 0.5)\n    (r.0 + n, r.1 + 1.0)\n  }")
    w("}")
    w("fn main() {")
    w("  var acc = 0.0")
    w("  for i in 0..9 {")
    w("    let a = i * 2 + 1")
    w("    let b = i + 3")
    w("    let x = i.to[Float]() * 0.5")
    w("    let y = x + 1.0")
    for i, sh in enumerate(shapes):
        extra = ", 1, 2, 3, 4, 5, 6, 7, 8" if False else ""
        sig_extra = None
    # which producers take extras
    src = "\n".join(out)
    takes = {i for i in range(len(shapes)) if f"fn mk{i}(a: Int, b: Int, x: Float, y: Float, k: Int, e0" in src}
    for i, sh in enumerate(shapes):
        ex = ", i, i + 1, i + 2, 3, 4, 5, 6, 7" if i in takes else ""
        w(f"    let v{i} = mk{i}(a, b, x, y, i{ex})")
    def inline_use(i, sh, v, ind):
        k, n, p = sh
        pf = lambda t, e: part_f(t, e)
        if k == "tuple":
            return [f"{ind}acc = acc + " + " + ".join(pf(t, f"{v}.{j}") for j, t in enumerate(p))]
        if k == "struct":
            return [f"{ind}acc = acc + " + " + ".join(pf(t, f"{v}.f{j}") for j, t in enumerate(p))]
        lines = [f"{ind}match {v} {{"]
        if k == "enum":
            for j, vv in enumerate(p):
                names = [f"p{m}" for m in range(len(vv))]
                pat = f"V{j}" + (("(" + ", ".join(names) + ")") if vv else "")
                body = " + ".join([f"{j}.5"] + [pf(t, nm) for t, nm in zip(vv, names)])
                lines.append(f"{ind}  {pat} => acc = acc + {body}")
        elif k == "opt":
            lines.append(f"{ind}  some(q) => acc = acc + {pf(p[0], 'q')} + 0.5")
            lines.append(f"{ind}  none => acc = acc - 1.5")
        else:
            lines.append(f"{ind}  ok(q) => acc = acc + {pf(p[0], 'q')} + 0.25")
            lines.append(f"{ind}  err(e) => acc = acc + {pf(p[1], 'e')} - 3.0")
        lines.append(f"{ind}}}")
        return lines

    for i, sh in enumerate(shapes):
        if r.random() < 0.8:
            for l in inline_use(i, sh, f"v{i}", "    "):
                w(l)
        else:
            w(f"    acc = acc + use{i}(v{i})")
    # nested, function value, closure, held across calls
    for i in [j for j in range(len(shapes)) if j not in takes][:3]:
        ex = ""
        w(f"    let g{i} = mk{i}")
        w(f"    acc = acc + use{i}(g{i}(b, a, y, x, 2{ex}))")
        w(f"    let c{i} = |m: Int| use{i}(mk{i}(m, a, x, y, 1{ex}))")
        w(f"    acc = acc + c{i}(i)")
    w("    let held = mk0(a, b, x, y, i" + (", 1, 2, 3, 4, 5, 6, 7, 8" if 0 in takes else "") + ")")
    w("    let other = rec(i, x)")
    w("    acc = acc + other.1 + other.0.to[Float]() + use0(held)")
    w('    print("{i} {acc}")')
    w("  }")
    w("}")
    return "\n".join(out) + "\n"


def run(cmd, cwd, env=None, timeout=180):
    e = dict(os.environ)
    if env:
        e.update(env)
    try:
        p = subprocess.run(cmd, capture_output=True, text=True, timeout=timeout, cwd=cwd, env=e)
    except subprocess.TimeoutExpired:
        return ("timeout", "", "")
    err = [l for l in p.stderr.splitlines() if l.startswith("error")]
    return (p.returncode, p.stdout, err[0] if err else "")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--siq", required=True)
    ap.add_argument("--work", required=True)
    ap.add_argument("--seeds", nargs=2, type=int, default=[1, 50])
    ap.add_argument("--keep", action="store_true")
    ap.add_argument("--target", default="")
    a = ap.parse_args()
    os.makedirs(a.work, exist_ok=True)
    bad = 0
    caught = {}
    for seed in range(a.seeds[0], a.seeds[0] + a.seeds[1]):
        src = os.path.join(a.work, f"aggret-{seed}.sq")
        with open(src, "w", newline="\n") as f:
            f.write(program(seed))
        want = run([a.siq, "run", "--no-opt", src], a.work)
        got = {"interp": run([a.siq, "run", src], a.work)}
        for tag, flags, env in (
            ("native", [], None),
            ("native-noopt", ["--no-opt"], None),
            ("native-leaks", ["--check-leaks", "--verify-regs"], None),
            ("noopt-regs", ["--no-opt", "--verify-regs"], None),
            ("noregret", ["--no-opt"], {"SIQ_NO_REGRET": "1"}),
        ):
            exe = os.path.join(a.work, f"aggret-{seed}-{tag}{EXE}")
            b = subprocess.run([a.siq, "build", src, "-o", exe] + flags, capture_output=True, text=True, cwd=a.work, env={**os.environ, **(env or {})})
            got[tag] = run([exe], a.work) if b.returncode == 0 else ("build", b.stderr[-300:], "")
            if os.path.exists(exe):
                os.remove(exe)
        if want[0] != 0:
            print(f"seed {seed}: the oracle failed: {want[2]!r} {want[1][-200:]!r}", flush=True)
        diff = [t for t, v in got.items() if v != want]
        for m in ("swap_int", "swap_float"):
            exe = os.path.join(a.work, f"aggret-{seed}-{m}{EXE}")
            b = subprocess.run([a.siq, "build", src, "-o", exe], capture_output=True, text=True, cwd=a.work, env={**os.environ, "SIQ_AGG_MUTANT": m})
            res = run([exe], a.work) if b.returncode == 0 else ("build", "", "")
            caught[m] = caught.get(m, 0) + (1 if res != want else 0)
            if os.path.exists(exe):
                os.remove(exe)
        if diff:
            bad += 1
            print(f"seed {seed}: differs on {diff} (want {want[0]} {want[2]!r})", flush=True)
        elif not a.keep:
            os.remove(src)
    print(f"{a.seeds[1]} programs, {bad} findings; the wrong builds were caught on {caught}")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
