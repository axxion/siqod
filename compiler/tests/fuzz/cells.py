"""Random programs that read and store cells `g[R][C]` of a list of lists by constants (9.814, `opt.cell_fwd`, `opt.cell_sink`, `opt.cell_promote`), run everywhere.

    python cells.py --siq PATH --work DIR --seeds FIRST COUNT [--keep]

A program is made from the seed alone: a list of lists of `Int`, `Float` or `F32` (some rows short), helper functions whose bodies are straight-line code or loops (a count that
is written out, one that is not, one that is a parameter, with an exit by `break`) that read and store constant cells in sums, `let`s and `if`s, sometimes with a column that
is the loop variable (it may be the cell that a constant names), a cell out of the row or a row out of the list, and a `main` that calls them between names that hold the list,
a row of it or a closure of a row, and prints. The interpreter without the optimizer is the oracle; the interpreter with it, with
`--always-copy`, and native code with and without the optimizer (and with `--check-leaks`) must give the same standard output, the same status and the same first line of the error.
A finding is the file `DIR/cells-SEED.sq` and a line on standard output. Nothing is downloaded; the scratch files are in DIR.
"""
import argparse
import os
import random
import subprocess
import sys

EXE = ".exe" if os.name == "nt" else ""


def program(seed):
    r = random.Random(seed * 104729 + 31)
    kind = r.choice(["Int", "Float", "F32"])
    flt = kind != "Int"
    T = kind
    nrows = r.choice([2, 3, 4, 5])
    width = r.choice([6, 8, 12])
    lit = (lambda v: f"{v}.0") if flt else (lambda v: f"{v}")
    out = []
    w = out.append
    w(f"fn mk() -> List[List[{T}]] {{")
    w(f"  var g: List[List[{T}]] = []")
    for i in range(nrows):
        n = width if r.random() < 0.88 else r.choice([2, 3, 5])
        w(f"  g.push([{', '.join(lit(i * 7 + k) for k in range(n))}])")
    w("  g")
    w("}")

    def row():
        return str(r.randrange(nrows) if r.random() < 0.99 else nrows + r.choice([0, 1]))

    def col(var):
        c = r.random()
        if var and c < 0.15:
            return r.choice(["k % 3", "k % 4", "k"])
        if c < 0.99:
            return str(r.randrange(min(width, 6)))
        return str(width + r.choice([0, 1]))

    def cell(var):
        return f"g[{row()}][{col(var)}]"

    def val(ind, var, depth=0):
        c = r.random()
        if c < 0.55 or depth > 1:
            return cell(var)
        if c < 0.75:
            return lit(r.choice([1, 2, 3]))
        if c < 0.9:
            return f"({val(ind, var, depth + 1)} {r.choice(['+', '-'])} {val(ind, var, depth + 1)})"
        if var and flt:
            return f"(k % 4).to[{T}]() * {lit(2)}"
        return f"{val(ind, var, depth + 1)} * {lit(2)}"

    def stmt(ind, var):
        k = r.randrange(7)
        op = r.choice(["+", "-"])
        if k <= 1:
            return [f"{ind}{cell(var)} {op}= {val(ind, var)}"]
        if k == 2:
            return [f"{ind}{cell(var)} = {val(ind, var)}"]
        if k == 3:
            t = f"t{r.randrange(100)}"
            return [f"{ind}let {t} = {cell(var)}", f"{ind}{cell(var)} = {t} {op} {val(ind, var)}", f"{ind}{cell(var)} {op}= {t}"]
        if k == 4:
            return [f"{ind}if {val(ind, var)} > {lit(5)} {{", f"{ind}  {cell(var)} {op}= {lit(1)}", f"{ind}}}"]
        if k == 5 and var:
            return [f"{ind}{cell(var)} {op}= {val(ind, var)} * {val(ind, var)}"]
        return [f"{ind}{cell(var)} {op}= {cell(var)} * {lit(1)}"]

    nfn = r.choice([2, 3])
    for fi in range(nfn):
        mode = r.choice(["block", "small", "big", "param", "param", "nested"])
        w(f"fn c{fi}(mut g: List[List[{T}]], n: Int) {{")
        if mode == "block":
            for _ in range(r.choice([5, 9, 14])):
                out.extend(stmt("  ", False))
        elif mode == "nested":
            cnt = r.choice([2, 3])
            w(f"  for a in 0..{cnt} {{")
            w(f"    for b in (a + 1)..{cnt + 1} {{")
            for _ in range(r.choice([3, 5])):
                out.extend(stmt("      ", False))
            w("    }")
            w("  }")
        else:
            cnt = {"small": str(r.choice([2, 3, 5, 8])), "big": str(r.choice([12, 30])), "param": "n"}[mode]
            w(f"  for k in 0..{cnt} {{")
            for _ in range(r.choice([2, 3, 4])):
                out.extend(stmt("    ", True))
            if r.random() < 0.2:
                w(f"    if k > {r.choice([1, 2, 3])} {{")
                w("      break")
                w("    }")
            w("  }")
        w("}")
    w(f"fn grab(own g: List[List[{T}]], n: Int) -> List[List[{T}]] {{")
    w("  var h = g")
    w(f"  c{r.randrange(nfn)}(mut h, n)")
    w("  h")
    w("}")
    w("var g = mk()")
    w(f"var held: List[List[{T}]] = []")
    w(f"var snaps: List[List[List[{T}]]] = []")
    for step in range(r.choice([4, 6, 8])):
        act = r.randrange(9)
        i, j = r.randrange(nrows), r.randrange(nrows)
        n = r.choice([0, 1, 2, 3, 4, 7, 10])
        if act <= 3:
            w(f"c{r.randrange(nfn)}(mut g, {n})")
        elif act == 4:
            w("snaps.push(g)")
        elif act == 5:
            w(f"g[{i}] = g[{j}]")
        elif act == 6:
            w(f"held.push(g[{i}])")
        elif act == 7:
            w(f"let rw{step} = g[{i}]")
            w(f"let cl{step} = || rw{step}[0]")
            w(f"c{r.randrange(nfn)}(mut g, {n})")
            w(f'print("{{cl{step}()}}")')
        else:
            w(f"let ka{step} = g")
            w(f"let ob{step} = grab(own g, {n})")
            w(f'print("{{ka{step}}} {{ob{step}}}")')
            w(f"g = ob{step}")
        w('print("{g}")')
    w('print("{snaps} {held}")')
    return "\n".join(out) + "\n"


def run(cmd, cwd, timeout=120):
    try:
        p = subprocess.run(cmd, capture_output=True, text=True, timeout=timeout, cwd=cwd)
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
    a = ap.parse_args()
    os.makedirs(a.work, exist_ok=True)
    bad = 0
    for seed in range(a.seeds[0], a.seeds[0] + a.seeds[1]):
        src = os.path.join(a.work, f"cells-{seed}.sq")
        with open(src, "w", newline="\n") as f:
            f.write(program(seed))
        want = run([a.siq, "run", "--no-opt", src], a.work)
        got = {"interp": run([a.siq, "run", src], a.work), "always-copy": run([a.siq, "run", "--always-copy", src], a.work)}
        for tag, flags in (("native", []), ("native-noopt", ["--no-opt"]), ("native-leaks", ["--check-leaks"])):
            exe = os.path.join(a.work, f"cells-{seed}-{tag}{EXE}")
            b = subprocess.run([a.siq, "build", src, "-o", exe] + flags, capture_output=True, text=True, cwd=a.work)
            got[tag] = run([exe], a.work) if b.returncode == 0 else ("build", b.stderr[-200:], "")
            if os.path.exists(exe):
                os.remove(exe)
        diff = [t for t, v in got.items() if v != want]
        if diff:
            bad += 1
            print(f"seed {seed}: differs on {diff} (want {want[0]} {want[2]!r})", flush=True)
        elif not a.keep:
            os.remove(src)
    print(f"{a.seeds[1]} programs, {bad} findings")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
